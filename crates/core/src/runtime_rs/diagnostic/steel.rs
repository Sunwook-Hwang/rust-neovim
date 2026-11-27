//! Steel bindings for `rvim/diagnostic` (Chunk G request §4).
//!
//! Exports `module() -> BuiltInModule` with dashed names: `diagnostic-config`,
//! `diagnostic-count`, `diagnostic-enable`, `diagnostic-get`, `diagnostic-is-enabled`,
//! `diagnostic-is-enabled?`, `diagnostic-severity`, `diagnostic-open-float`,
//! `diagnostic-jump`, `diagnostic-setloclist`, `diagnostic-setqflist`,
//! `diagnostic-toqflist`, `diagnostic-status`, and `diagnostic-reset`.
//! Every entry point catches panics so no unwind crosses `extern "C"`.

use std::panic::{self, AssertUnwindSafe};

use steel::rerrs::ErrorKind;
use steel::steel_vm::builtin::{Arity, BuiltInModule};
use steel::steel_vm::register_fn::RegisterFn;
use steel::{SteelErr, SteelVal};

use super::{
    Diagnostic, DiagnosticCode, DiagnosticConfig, EnableFilter, FloatOpts, GetOpts, JumpOpts,
    QfItem, Severity, SeverityFilter, SeveritySort, SignsConfig, UnderlineConfig,
    VirtualLinesConfig, VirtualTextConfig, active_entries, config, count, enable, fromqflist, get,
    get_next, get_prev, hide_in_editor, is_enabled, match_pattern, namespace_ids,
    open_float_content, reset_in_editor, set_in_editor, show_in_editor, status, toqflist,
};
use crate::script::Object;
use crate::steel::{object_to_steel, steel_to_object};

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

fn diagnostic_count(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let bufnr = resolve_opt_bufnr(match args.first() {
            Some(SteelVal::IntV(n)) => Some(*n as i32),
            _ => None,
        });
        let mut opts = GetOpts::default();
        if let Some(val) = args.get(1)
            && let Object::Dict(entries) = steel_to_object(val)?
        {
            for (k, v) in entries {
                match (k.as_str(), v) {
                    ("namespace", Object::Int(n)) => opts.namespace = Some(n as u32),
                    ("lnum", Object::Int(n)) => opts.lnum = Some(n.max(0) as u32),
                    ("severity", sv) => opts.severity = parse_severity_filter(&sv),
                    _ => {}
                }
            }
        }
        let counts = count(bufnr, &opts);
        let arr = Object::Array(vec![
            Object::Int(counts[1] as i64),
            Object::Int(counts[2] as i64),
            Object::Int(counts[3] as i64),
            Object::Int(counts[4] as i64),
        ]);
        object_to_steel(&arr)
    })
}

fn diagnostic_open_float(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let mut bufnr = 0i32;
        let mut pos = (0u32, 0u32);
        let mut opts = FloatOpts::default();
        if let Some(val) = args.first()
            && let Object::Dict(entries) = steel_to_object(val)?
        {
            for (k, v) in entries {
                match (k.as_str(), v) {
                    ("bufnr", Object::Int(n)) => bufnr = n as i32,
                    ("namespace", Object::Int(n)) => opts.namespace = Some(n as u32),
                    ("lnum", Object::Int(n)) => pos.0 = n.max(0) as u32,
                    ("col", Object::Int(n)) => pos.1 = n.max(0) as u32,
                    ("pos", Object::Array(ref arr)) if arr.len() >= 2 => {
                        if let (Object::Int(l), Object::Int(c)) = (&arr[0], &arr[1]) {
                            pos = ((*l).max(0) as u32, (*c).max(0) as u32);
                        }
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
                    ("highlights".to_string(), hl_arr),
                ]);
                object_to_steel(&obj)
            }
            None => Ok(SteelVal::BoolV(false)),
        }
    })
}

fn diagnostic_jump(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let mut opts = JumpOpts::default();
        if let Some(val) = args.first()
            && let Object::Dict(entries) = steel_to_object(val)?
        {
            for (k, v) in entries {
                match (k.as_str(), v) {
                    ("count", Object::Int(n)) => opts.count = n as i32,
                    ("bufnr", Object::Int(n)) => opts.bufnr = Some(resolve_bufnr(n as i32)),
                    ("namespace", Object::Int(n)) => opts.namespace = Some(n as u32),
                    ("wrap", Object::Bool(b)) => opts.wrap = b,
                    ("severity", sv) => opts.severity = parse_severity_filter(&sv),
                    ("pos", Object::Array(ref arr)) if arr.len() >= 2 => {
                        if let (Object::Int(l), Object::Int(c)) = (&arr[0], &arr[1]) {
                            opts.pos = ((*l).max(0) as u32, (*c).max(0) as u32);
                        }
                    }
                    _ => {}
                }
            }
        }
        let target = if opts.count < 0 {
            opts.count = opts.count.saturating_neg();
            get_prev(&opts)
        } else {
            get_next(&opts)
        };
        match target {
            Some(d) => {
                let obj = Object::Dict(vec![
                    ("bufnr".to_string(), Object::Int(i64::from(d.bufnr))),
                    ("lnum".to_string(), Object::Int(i64::from(d.lnum))),
                    ("col".to_string(), Object::Int(i64::from(d.col))),
                    (
                        "severity".to_string(),
                        Object::Int(i64::from(d.severity as u8)),
                    ),
                    ("message".to_string(), Object::Str(d.message)),
                ]);
                object_to_steel(&obj)
            }
            None => Ok(SteelVal::BoolV(false)),
        }
    })
}

fn diagnostic_to_object(d: Diagnostic) -> Object {
    let mut entries = vec![
        ("bufnr".to_string(), Object::Int(i64::from(d.bufnr))),
        ("lnum".to_string(), Object::Int(i64::from(d.lnum))),
        ("end_lnum".to_string(), Object::Int(i64::from(d.end_lnum))),
        ("col".to_string(), Object::Int(i64::from(d.col))),
        ("end_col".to_string(), Object::Int(i64::from(d.end_col))),
        (
            "severity".to_string(),
            Object::Int(i64::from(d.severity as u8)),
        ),
        ("message".to_string(), Object::Str(d.message)),
        ("namespace".to_string(), Object::Int(i64::from(d.namespace))),
    ];
    if let Some(source) = d.source {
        entries.push(("source".to_string(), Object::Str(source)));
    }
    if let Some(code) = d.code {
        let code_obj = match code {
            DiagnosticCode::Int(n) => Object::Int(n),
            DiagnosticCode::Str(s) => Object::Str(s),
        };
        entries.push(("code".to_string(), code_obj));
    }
    Object::Dict(entries)
}

fn object_to_diagnostic(obj: &Object) -> Option<Diagnostic> {
    let Object::Dict(entries) = obj else {
        return None;
    };
    let mut bufnr = 0i32;
    let mut lnum = 0u32;
    let mut end_lnum: Option<u32> = None;
    let mut col = 0u32;
    let mut end_col: Option<u32> = None;
    let mut severity = Severity::Error;
    let mut message = String::new();
    let mut source = None;
    let mut code = None;
    let mut namespace = 0u32;
    for (k, v) in entries {
        match (k.as_str(), v) {
            ("bufnr", Object::Int(n)) => bufnr = *n as i32,
            ("lnum", Object::Int(n)) => lnum = (*n).max(0) as u32,
            ("end_lnum", Object::Int(n)) => end_lnum = Some((*n).max(0) as u32),
            ("col", Object::Int(n)) => col = (*n).max(0) as u32,
            ("end_col", Object::Int(n)) => end_col = Some((*n).max(0) as u32),
            ("severity", Object::Int(n)) => {
                if let Some(s) = Severity::from_u8(*n as u8) {
                    severity = s;
                }
            }
            ("message", Object::Str(s)) => message = s.clone(),
            ("source", Object::Str(s)) => source = Some(s.clone()),
            ("code", Object::Int(n)) => code = Some(DiagnosticCode::Int(*n)),
            ("code", Object::Str(s)) => code = Some(DiagnosticCode::Str(s.clone())),
            ("namespace", Object::Int(n)) => namespace = (*n).max(0) as u32,
            _ => {}
        }
    }
    let mut d = Diagnostic::new(bufnr, lnum, col, severity, message);
    d.end_lnum = end_lnum.unwrap_or(lnum);
    d.end_col = end_col.unwrap_or(col);
    d.source = source;
    d.code = code;
    d.namespace = namespace;
    Some(d)
}

fn qf_items_to_steel(items: Vec<super::QfItem>) -> Result<SteelVal, SteelErr> {
    let arr = Object::Array(
        items
            .into_iter()
            .map(|q| {
                Object::Dict(vec![
                    ("bufnr".to_string(), Object::Int(i64::from(q.bufnr))),
                    ("lnum".to_string(), Object::Int(i64::from(q.lnum))),
                    ("end_lnum".to_string(), Object::Int(i64::from(q.end_lnum))),
                    ("col".to_string(), Object::Int(i64::from(q.col))),
                    ("end_col".to_string(), Object::Int(i64::from(q.end_col))),
                    ("text".to_string(), Object::Str(q.text)),
                    ("type".to_string(), Object::Str(q.kind.to_string())),
                ])
            })
            .collect(),
    );
    object_to_steel(&arr)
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
        let mut opts = GetOpts::default();
        if let Some(val) = args.get(1)
            && !matches!(val, SteelVal::Void | SteelVal::BoolV(false))
            && let Object::Dict(entries) = steel_to_object(val)?
        {
            for (k, v) in entries {
                match (k.as_str(), v) {
                    ("namespace" | "ns_id", Object::Int(n)) => opts.namespace = Some(n as u32),
                    ("lnum", Object::Int(n)) => opts.lnum = Some(n.max(0) as u32),
                    ("severity", sv) => opts.severity = parse_severity_filter(&sv),
                    _ => {}
                }
            }
        }
        let arr = Object::Array(
            get(bufnr, &opts)
                .into_iter()
                .map(diagnostic_to_object)
                .collect(),
        );
        object_to_steel(&arr)
    })
}

fn diagnostic_toqflist(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let Some(val) = args.first() else {
            return qf_items_to_steel(Vec::new());
        };
        let obj = steel_to_object(val)?;
        let diags: Vec<Diagnostic> = match obj {
            Object::Array(items) => items.iter().filter_map(object_to_diagnostic).collect(),
            _ => Vec::new(),
        };
        qf_items_to_steel(toqflist(&diags))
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
        enable(enabled, filter);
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
        let obj = steel_to_object(&args[2])?;
        let diags: Vec<Diagnostic> = match obj {
            Object::Array(items) => items
                .iter()
                .filter_map(|item| {
                    let mut d = object_to_diagnostic(item)?;
                    d.bufnr = buf;
                    d.namespace = ns;
                    Some(d)
                })
                .collect(),
            _ => Vec::new(),
        };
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

fn parse_jump_opts(arg: Option<&SteelVal>, default_count: i32) -> Result<JumpOpts, SteelErr> {
    let mut opts = JumpOpts {
        count: default_count,
        ..JumpOpts::default()
    };
    if let Some(val) = arg
        && !matches!(val, SteelVal::Void | SteelVal::BoolV(false))
        && let Object::Dict(entries) = steel_to_object(val)?
    {
        for (k, v) in entries {
            match (k.as_str(), v) {
                ("count", Object::Int(n)) => opts.count = n as i32,
                ("bufnr", Object::Int(n)) => opts.bufnr = Some(n as i32),
                ("namespace", Object::Int(n)) => opts.namespace = Some(n as u32),
                ("wrap", Object::Bool(b)) => opts.wrap = b,
                ("severity", sv) => opts.severity = parse_severity_filter(&sv),
                ("pos", Object::Array(ref arr)) if arr.len() >= 2 => {
                    if let (Object::Int(l), Object::Int(c)) = (&arr[0], &arr[1]) {
                        opts.pos = ((*l).max(0) as u32, (*c).max(0) as u32);
                    }
                }
                _ => {}
            }
        }
    }
    Ok(opts)
}

fn diagnostic_get_next(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let opts = parse_jump_opts(args.first(), 1)?;
        match get_next(&opts) {
            Some(d) => object_to_steel(&diagnostic_to_object(d)),
            None => Ok(SteelVal::BoolV(false)),
        }
    })
}

fn diagnostic_get_prev(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let opts = parse_jump_opts(args.first(), 1)?;
        match get_prev(&opts) {
            Some(d) => object_to_steel(&diagnostic_to_object(d)),
            None => Ok(SteelVal::BoolV(false)),
        }
    })
}

fn diagnostic_get_next_pos(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let opts = parse_jump_opts(args.first(), 1)?;
        match get_next(&opts) {
            Some(d) => object_to_steel(&Object::Array(vec![
                Object::Int(i64::from(d.lnum)),
                Object::Int(i64::from(d.col)),
            ])),
            None => Ok(SteelVal::BoolV(false)),
        }
    })
}

fn diagnostic_get_prev_pos(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let opts = parse_jump_opts(args.first(), 1)?;
        match get_prev(&opts) {
            Some(d) => object_to_steel(&Object::Array(vec![
                Object::Int(i64::from(d.lnum)),
                Object::Int(i64::from(d.col)),
            ])),
            None => Ok(SteelVal::BoolV(false)),
        }
    })
}

fn diagnostic_goto_next(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let opts = parse_jump_opts(args.first(), 1)?;
        match get_next(&opts) {
            Some(d) => object_to_steel(&diagnostic_to_object(d)),
            None => Ok(SteelVal::BoolV(false)),
        }
    })
}

fn diagnostic_goto_prev(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let opts = parse_jump_opts(args.first(), 1)?;
        match get_prev(&opts) {
            Some(d) => object_to_steel(&diagnostic_to_object(d)),
            None => Ok(SteelVal::BoolV(false)),
        }
    })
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
        let arr = Object::Array(
            fromqflist(&qf_items)
                .into_iter()
                .map(diagnostic_to_object)
                .collect(),
        );
        object_to_steel(&arr)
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
        let out = Object::Dict(vec![
            ("name".to_string(), Object::Str(format!("ns_{ns}"))),
            ("user_data".to_string(), Object::Dict(Vec::new())),
        ]);
        object_to_steel(&out)
    })
}

fn diagnostic_get_namespaces(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let mut map = steel::HashMap::new();
        for ns in namespace_ids() {
            let meta = Object::Dict(vec![
                ("name".to_string(), Object::Str(format!("ns_{ns}"))),
                ("user_data".to_string(), Object::Dict(Vec::new())),
            ]);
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
            Some(d) => object_to_steel(&diagnostic_to_object(d)),
            None => Ok(SteelVal::BoolV(false)),
        }
    })
}

/// Builds the `rvim/diagnostic` Steel `BuiltInModule` for registration by Chunk B.
pub(crate) fn module() -> BuiltInModule {
    let mut m = BuiltInModule::new("rvim/diagnostic");
    m.register_fn("diagnostic-severity", diagnostic_severity);
    m.register_fn("diagnostic-status", diagnostic_status);
    m.register_native_fn("diagnostic-config", diagnostic_config, Arity::Range(0, 2));
    m.register_native_fn("diagnostic-count", diagnostic_count, Arity::Range(0, 2));
    m.register_native_fn("diagnostic-enable", diagnostic_enable, Arity::Range(0, 2));
    m.register_native_fn("diagnostic-get", diagnostic_get, Arity::Range(0, 2));
    m.register_native_fn(
        "diagnostic-is-enabled",
        diagnostic_is_enabled,
        Arity::Range(0, 1),
    );
    m.register_native_fn(
        "diagnostic-is-enabled?",
        diagnostic_is_enabled,
        Arity::Range(0, 1),
    );
    m.register_native_fn(
        "diagnostic-open-float",
        diagnostic_open_float,
        Arity::Range(0, 1),
    );
    m.register_native_fn("diagnostic-jump", diagnostic_jump, Arity::Range(0, 1));
    m.register_native_fn(
        "diagnostic-setqflist",
        diagnostic_setqflist,
        Arity::Range(0, 1),
    );
    m.register_native_fn(
        "diagnostic-setloclist",
        diagnostic_setloclist,
        Arity::Range(0, 1),
    );
    m.register_native_fn("diagnostic-toqflist", diagnostic_toqflist, Arity::Exact(1));
    m.register_native_fn(
        "diagnostic-fromqflist",
        diagnostic_fromqflist,
        Arity::Exact(1),
    );
    m.register_native_fn("diagnostic-reset", diagnostic_reset, Arity::Range(0, 2));
    m.register_native_fn("diagnostic-set", diagnostic_set, Arity::Range(3, 4));
    m.register_native_fn("diagnostic-show", diagnostic_show, Arity::Range(0, 4));
    m.register_native_fn("diagnostic-hide", diagnostic_hide, Arity::Range(0, 2));
    m.register_native_fn(
        "diagnostic-get-next",
        diagnostic_get_next,
        Arity::Range(0, 1),
    );
    m.register_native_fn(
        "diagnostic-get-prev",
        diagnostic_get_prev,
        Arity::Range(0, 1),
    );
    m.register_native_fn(
        "diagnostic-get-next-pos",
        diagnostic_get_next_pos,
        Arity::Range(0, 1),
    );
    m.register_native_fn(
        "diagnostic-get-prev-pos",
        diagnostic_get_prev_pos,
        Arity::Range(0, 1),
    );
    m.register_native_fn(
        "diagnostic-goto-next",
        diagnostic_goto_next,
        Arity::Range(0, 1),
    );
    m.register_native_fn(
        "diagnostic-goto-prev",
        diagnostic_goto_prev,
        Arity::Range(0, 1),
    );
    m.register_native_fn(
        "diagnostic-get-namespace",
        diagnostic_get_namespace,
        Arity::Exact(1),
    );
    m.register_native_fn(
        "diagnostic-get-namespaces",
        diagnostic_get_namespaces,
        Arity::Exact(0),
    );
    m.register_native_fn(
        "diagnostic-match-line",
        diagnostic_match_line,
        Arity::Range(1, 3),
    );
    m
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
                (define cfg (diagnostic-config (hash 'severity_sort #t) 9101))
                (define qf (diagnostic-setqflist (hash 'bufnr 9102 'namespace 9101)))
                (define ll (diagnostic-setloclist (hash 'bufnr 9102 'namespace 9101)))
                (define jumped (diagnostic-jump (hash 'count 1 'bufnr 9102 'namespace 9101 'pos (list 1 0))))
                (define flt (diagnostic-open-float (hash 'bufnr 9102 'namespace 9101 'pos (list 1 0))))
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
                      (hash-ref jumped "message")
                      (hash-ref flt "lines")
                      st)
                "#,
            )
            .expect("steel diagnostic eval failed");
        let last = res.last().expect("result");
        let s = format!("{last:?}");
        assert!(
            s.contains("1 2 2 #true #false #true 2 2 \"warn two\""),
            "unexpected result: {s}"
        );
        assert!(s.contains("err one"), "missing float content: {s}");
    }
}
