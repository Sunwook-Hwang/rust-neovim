//! Steel bindings for `rvim/diagnostic` (Chunk G request §4).
//!
//! Exports `module() -> BuiltInModule` with `diagnostic-config`, `diagnostic-count`,
//! `diagnostic-severity`, `diagnostic-open-float`, `diagnostic-jump`,
//! `diagnostic-setloclist`, `diagnostic-setqflist`, plus `diagnostic-status` and
//! `diagnostic-reset`. Every entry point catches panics so no unwind crosses `extern "C"`.

use std::panic::{self, AssertUnwindSafe};

use steel::rerrs::ErrorKind;
use steel::steel_vm::builtin::{Arity, BuiltInModule};
use steel::steel_vm::register_fn::RegisterFn;
use steel::{SteelErr, SteelVal};

use super::{
    FloatOpts, GetOpts, JumpOpts, Severity, SeverityFilter, SeveritySort, SignsConfig,
    UnderlineConfig, VirtualLinesConfig, VirtualTextConfig, config, count, get, get_next, get_prev,
    open_float_content, reset_in_editor, status, toqflist,
};
use crate::script::Object;
use crate::steel::{object_to_steel, steel_to_object};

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
                for (k, v) in entries {
                    match k.as_str() {
                        "underline" => match v {
                            Object::Bool(false) => cfg.underline = None,
                            Object::Bool(true) => {
                                cfg.underline = Some(UnderlineConfig { severity: None });
                            }
                            Object::Dict(ref inner) => {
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
                            Object::Dict(ref inner) => {
                                let mut vt = VirtualTextConfig::default();
                                for (ik, iv) in inner {
                                    match (ik.as_str(), iv) {
                                        ("spacing", Object::Int(n)) => {
                                            vt.spacing = (*n).max(0) as u16
                                        }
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
                            _ => {}
                        },
                        "update_in_insert" => {
                            if let Object::Bool(b) = v {
                                cfg.update_in_insert = b;
                            }
                        }
                        "severity_sort" => {
                            if let Object::Bool(b) = v {
                                cfg.severity_sort = if b {
                                    SeveritySort::Ascending
                                } else {
                                    SeveritySort::Disabled
                                };
                            }
                        }
                        _ => {}
                    }
                }
            }
            config(Some(cfg), ns)
        } else {
            config(None, ns)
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
            (
                "severity_sort".to_string(),
                Object::Bool(updated.severity_sort != SeveritySort::Disabled),
            ),
        ]);
        object_to_steel(&out)
    })
}

fn diagnostic_count(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let bufnr = match args.first() {
            Some(SteelVal::IntV(n)) => Some(*n as i32),
            _ => None,
        };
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
                    _ => {}
                }
            }
        }
        match open_float_content(Some(bufnr), pos, &opts) {
            Some(content) => {
                let obj = Object::Dict(vec![
                    (
                        "lines".to_string(),
                        Object::Array(content.lines.into_iter().map(Object::Str).collect()),
                    ),
                    (
                        "header".to_string(),
                        content.header.map_or(Object::Nil, Object::Str),
                    ),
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

fn diagnostic_qflist_items(
    args: &[SteelVal],
    default_buf: Option<i32>,
) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let mut bufnr = default_buf;
        let mut opts = GetOpts::default();
        if let Some(val) = args.first()
            && let Object::Dict(entries) = steel_to_object(val)?
        {
            for (k, v) in entries {
                match (k.as_str(), v) {
                    ("bufnr", Object::Int(n)) => bufnr = Some(n as i32),
                    ("namespace", Object::Int(n)) => opts.namespace = Some(n as u32),
                    ("severity", sv) => opts.severity = parse_severity_filter(&sv),
                    _ => {}
                }
            }
        }
        let items = toqflist(&get(bufnr, &opts));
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
    })
}

fn diagnostic_setqflist(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    diagnostic_qflist_items(args, None)
}

fn diagnostic_setloclist(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    diagnostic_qflist_items(args, Some(0))
}

fn diagnostic_status(bufnr: i32) -> Result<SteelVal, SteelErr> {
    guard(|| Ok(SteelVal::StringV(status(bufnr).into())))
}

fn diagnostic_reset(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let ns = match args.first() {
            Some(SteelVal::IntV(n)) => Some(*n as u32),
            _ => None,
        };
        let buf = match args.get(1) {
            Some(SteelVal::IntV(n)) => Some(*n as i32),
            _ => None,
        };
        reset_in_editor(ns, buf);
        Ok(SteelVal::Void)
    })
}

/// Builds the `rvim/diagnostic` Steel `BuiltInModule` for registration by Chunk B.
pub(crate) fn module() -> BuiltInModule {
    let mut m = BuiltInModule::new("rvim/diagnostic");
    m.register_fn("diagnostic-severity", diagnostic_severity);
    m.register_fn("diagnostic-status", diagnostic_status);
    m.register_native_fn("diagnostic-config", diagnostic_config, Arity::Range(0, 2));
    m.register_native_fn("diagnostic-count", diagnostic_count, Arity::Range(0, 2));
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
    m.register_native_fn("diagnostic-reset", diagnostic_reset, Arity::Range(0, 2));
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
                (define cfg (diagnostic-config (hash 'severity_sort #t) 9101))
                (define qf (diagnostic-setqflist (hash 'bufnr 9102 'namespace 9101)))
                (define ll (diagnostic-setloclist (hash 'bufnr 9102 'namespace 9101)))
                (define jumped (diagnostic-jump (hash 'count 1 'bufnr 9102 'namespace 9101 'pos (list 1 0))))
                (define flt (diagnostic-open-float (hash 'bufnr 9102 'namespace 9101 'pos (list 1 0))))
                (define st (diagnostic-status 9102))
                (diagnostic-reset 9101 9102)
                (list (hash-ref sev "ERROR")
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
        assert!(s.contains("1 2 2 \"warn two\""), "unexpected result: {s}");
        assert!(s.contains("err one"), "missing float content: {s}");
    }
}
