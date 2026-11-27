//! Pure-Rust editor utilities for Steel & Rust subsystems (E-7 `glob_match`, E-8 `inspect_object`).
//!
//! Zero `unsafe`. Exposed both to Rust callers (`crate::steel::api::util::{glob_match, inspect_object}`)
//! and to Steel as `BuiltInModule "rvim/util"` (`glob-match`, `inspect`).

#![allow(dead_code)]

use steel::rerrs::ErrorKind;
use steel::rvals::{SteelByteVector, SteelString};
use steel::steel_vm::builtin::{
    Arity, BuiltInFunctionType, BuiltInModule, NativeFunctionDefinition,
};
use steel::{SteelErr, SteelVal};

use crate::script::Object;

// ---------------------------------------------------------------------------
// E-7: LSP 3.17 / `vim.glob.to_lpeg` glob matcher
// ---------------------------------------------------------------------------

/// Matches `path` against an LSP 3.17 / `vim.glob.to_lpeg` glob pattern.
///
/// Supported syntax:
/// - `*`: zero or more characters except `/`
/// - `**`: zero or more path segments (matches across `/`; `/**/` also matches `/`)
/// - `?`: any single character except `/`
/// - `[abc]`, `[a-z]`, `[!x]`, `[^x]`: character class (never matches `/`)
/// - `{a,b,c}`: nested brace alternation
/// - `\x`: literal character `x`
pub(crate) fn glob_match(pattern: &str, path: &str) -> bool {
    let expanded = expand_braces(pattern);
    expanded
        .iter()
        .any(|pat| glob_match_no_braces(pat.as_bytes(), path.as_bytes()))
}

fn expand_braces(pattern: &str) -> Vec<String> {
    let bytes = pattern.as_bytes();
    let mut open = None;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        if bytes[i] == b'{' {
            open = Some(i);
            break;
        }
        i += 1;
    }
    let Some(start) = open else {
        return vec![pattern.to_owned()];
    };

    let mut depth = 0usize;
    let mut parts = Vec::new();
    let mut part_start = start + 1;
    let mut close = None;
    i = start;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    parts.push(&pattern[part_start..i]);
                    close = Some(i);
                    break;
                }
            }
            b',' if depth == 1 => {
                parts.push(&pattern[part_start..i]);
                part_start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    let Some(end) = close else {
        return vec![pattern.to_owned()];
    };

    let prefix = &pattern[..start];
    let suffix = &pattern[end + 1..];
    let mut out = Vec::new();
    for part in parts {
        let combined = format!("{prefix}{part}{suffix}");
        out.extend(expand_braces(&combined));
    }
    out
}

fn glob_match_no_braces(pat: &[u8], text: &[u8]) -> bool {
    let mut memo = vec![0u8; (pat.len() + 1) * (text.len() + 1)];
    glob_dp(pat, text, 0, 0, &mut memo)
}

fn glob_dp(pat: &[u8], text: &[u8], pi: usize, ti: usize, memo: &mut [u8]) -> bool {
    let stride = text.len() + 1;
    let idx = pi * stride + ti;
    if memo[idx] != 0 {
        return memo[idx] == 2;
    }
    let matched = if pi == pat.len() {
        ti == text.len()
    } else if pat[pi] == b'*' {
        if pi + 1 < pat.len() && pat[pi + 1] == b'*' {
            // `**`: skip consecutive `*`
            let mut next_pi = pi + 2;
            while next_pi < pat.len() && pat[next_pi] == b'*' {
                next_pi += 1;
            }
            // `**/` can match zero directory segments (e.g. `**/foo.rs` matches `foo.rs`).
            (next_pi < pat.len()
                && pat[next_pi] == b'/'
                && glob_dp(pat, text, next_pi + 1, ti, memo))
                || glob_dp(pat, text, next_pi, ti, memo)
                || (ti < text.len() && glob_dp(pat, text, pi, ti + 1, memo))
        } else {
            // `*`: zero or more non-'/' bytes
            glob_dp(pat, text, pi + 1, ti, memo)
                || (ti < text.len() && text[ti] != b'/' && glob_dp(pat, text, pi, ti + 1, memo))
        }
    } else if pat[pi] == b'?' {
        ti < text.len() && text[ti] != b'/' && glob_dp(pat, text, pi + 1, ti + 1, memo)
    } else if pat[pi] == b'[' {
        if let Some((end, ok)) = match_char_class(pat, pi, text.get(ti).copied()) {
            ok && glob_dp(pat, text, end + 1, ti + 1, memo)
        } else {
            ti < text.len() && text[ti] == b'[' && glob_dp(pat, text, pi + 1, ti + 1, memo)
        }
    } else if pat[pi] == b'\\' && pi + 1 < pat.len() {
        ti < text.len() && text[ti] == pat[pi + 1] && glob_dp(pat, text, pi + 2, ti + 1, memo)
    } else {
        ti < text.len() && text[ti] == pat[pi] && glob_dp(pat, text, pi + 1, ti + 1, memo)
    };
    memo[idx] = if matched { 2 } else { 1 };
    matched
}

fn match_char_class(pat: &[u8], start: usize, ch: Option<u8>) -> Option<(usize, bool)> {
    let mut i = start + 1;
    if i >= pat.len() {
        return None;
    }
    let negated = pat[i] == b'!' || pat[i] == b'^';
    if negated {
        i += 1;
    }
    let mut found = false;
    let first = i;
    while i < pat.len() {
        if pat[i] == b']' && i > first {
            let Some(c) = ch else {
                return Some((i, false));
            };
            if c == b'/' {
                return Some((i, false));
            }
            return Some((i, if negated { !found } else { found }));
        }
        let lo = pat[i];
        if i + 2 < pat.len() && pat[i + 1] == b'-' && pat[i + 2] != b']' {
            let hi = pat[i + 2];
            if let Some(c) = ch
                && c >= lo
                && c <= hi
            {
                found = true;
            }
            i += 3;
        } else {
            if ch == Some(lo) {
                found = true;
            }
            i += 1;
        }
    }
    None
}

// ---------------------------------------------------------------------------
// E-8: `vim.inspect(value)` exact text over `crate::script::Object`
// ---------------------------------------------------------------------------

/// Formats a `crate::script::Object` using `vim.inspect` conventions (used by
/// `vim.lsp.rpc.format_rpc_error` and diagnostics/debugging).
pub(crate) fn inspect_object(val: &Object) -> String {
    inspect_object_with_opts(val, "\n", "  ")
}

/// Formats a `crate::script::Object` with explicit `newline` and `indent` strings,
/// matching `vim.inspect(val, { newline = ..., indent = ... })` (E-8 options).
pub(crate) fn inspect_object_with_opts(val: &Object, newline: &str, indent: &str) -> String {
    let mut out = String::new();
    write_inspect(val, 0, newline, indent, &mut out);
    out
}

fn is_lua_identifier(s: &str) -> bool {
    let mut bytes = s.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return false;
    }
    if !bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return false;
    }
    !matches!(
        s,
        "and"
            | "break"
            | "do"
            | "else"
            | "elseif"
            | "end"
            | "false"
            | "for"
            | "function"
            | "goto"
            | "if"
            | "in"
            | "local"
            | "nil"
            | "not"
            | "or"
            | "repeat"
            | "return"
            | "then"
            | "true"
            | "until"
            | "while"
    )
}

fn write_lua_quoted(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\0' => out.push_str("\\0"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                use core::fmt::Write as _;
                let _ = write!(out, "\\{}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write_indent(depth: usize, indent: &str, out: &mut String) {
    if indent.is_empty() {
        return;
    }
    for _ in 0..depth {
        out.push_str(indent);
    }
}

fn write_inspect(val: &Object, depth: usize, newline: &str, indent: &str, out: &mut String) {
    use core::fmt::Write as _;
    match val {
        Object::Nil => out.push_str("vim.NIL"),
        Object::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Object::Int(n) => {
            let _ = write!(out, "{n}");
        }
        Object::Float(f) => {
            if f.is_nan() {
                out.push_str("0/0");
            } else if f.is_infinite() {
                out.push_str(if f.is_sign_positive() {
                    "math.huge"
                } else {
                    "-math.huge"
                });
            } else {
                let _ = write!(out, "{f}");
            }
        }
        Object::Str(s) => {
            write_lua_quoted(s, out);
        }
        Object::Array(items) => {
            if items.is_empty() {
                out.push_str("{}");
                return;
            }
            let all_scalar = items.iter().all(|v| {
                !matches!(v, Object::Array(a) if !a.is_empty())
                    && !matches!(v, Object::Dict(d) if !d.is_empty())
            });
            if all_scalar {
                out.push_str("{ ");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    write_inspect(item, depth + 1, newline, indent, out);
                }
                out.push_str(" }");
            } else {
                out.push('{');
                out.push_str(newline);
                for (i, item) in items.iter().enumerate() {
                    write_indent(depth + 1, indent, out);
                    write_inspect(item, depth + 1, newline, indent, out);
                    if i + 1 < items.len() {
                        out.push(',');
                    }
                    out.push_str(newline);
                }
                write_indent(depth, indent, out);
                out.push('}');
            }
        }
        Object::Dict(pairs) => {
            if pairs.is_empty() {
                out.push_str("{}");
                return;
            }
            let mut sorted: Vec<(&str, &Object)> =
                pairs.iter().map(|(k, v)| (k.as_str(), v)).collect();
            sorted.sort_by(|a, b| a.0.cmp(b.0));
            out.push('{');
            out.push_str(newline);
            for (i, (k, v)) in sorted.iter().enumerate() {
                write_indent(depth + 1, indent, out);
                if is_lua_identifier(k) {
                    out.push_str(k);
                } else {
                    out.push('[');
                    write_lua_quoted(k, out);
                    out.push(']');
                }
                out.push_str(" = ");
                write_inspect(v, depth + 1, newline, indent, out);
                if i + 1 < sorted.len() {
                    out.push(',');
                }
                out.push_str(newline);
            }
            write_indent(depth, indent, out);
            out.push('}');
        }
        Object::Fn(_) => out.push_str("<function>"),
    }
}

// ---------------------------------------------------------------------------
// Steel BuiltInModule `"rvim/util"`
// ---------------------------------------------------------------------------

fn steel_glob_match(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 2 {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "Expected 2 arguments (pattern, path)".into(),
        ));
    }
    let (SteelVal::StringV(pat), SteelVal::StringV(path)) = (&args[0], &args[1]) else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "glob-match: pattern and path must be strings".into(),
        ));
    };
    Ok(SteelVal::BoolV(glob_match(pat.as_str(), path.as_str())))
}

fn steel_inspect(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.is_empty() || args.len() > 2 {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "Expected 1 or 2 arguments (value [opts])".into(),
        ));
    }
    let obj = crate::steel::steel_to_object(&args[0])?;
    let mut newline = "\n".to_owned();
    let mut indent = "  ".to_owned();
    if let Some(opts_val) = args.get(1)
        && !matches!(opts_val, SteelVal::Void | SteelVal::BoolV(false))
        && let Object::Dict(pairs) = crate::steel::steel_to_object(opts_val)?
    {
        for (k, v) in pairs {
            match (k.as_str(), v) {
                ("newline", Object::Str(s)) => newline = s,
                ("indent", Object::Str(s)) => indent = s,
                _ => {}
            }
        }
    }
    Ok(SteelVal::StringV(SteelString::from(
        inspect_object_with_opts(&obj, &newline, &indent).as_str(),
    )))
}

fn is_callable(v: &SteelVal) -> bool {
    matches!(
        v,
        SteelVal::Closure(_)
            | SteelVal::FuncV(_)
            | SteelVal::MutFunc(_)
            | SteelVal::BuiltIn(_)
            | SteelVal::BoxedFunction(_)
    )
}

fn steel_buf_call(
    ctx: &mut steel::steel_vm::VmCore<'_>,
    args: &[SteelVal],
) -> Option<Result<SteelVal, SteelErr>> {
    let _vm_guard = crate::steel::push_vm_core(ctx);
    Some(steel_buf_call_inner(args))
}

fn steel_buf_call_inner(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 2 {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "buf-call: expected 2 arguments (buf, thunk)".into(),
        ));
    }
    let SteelVal::IntV(buf) = args[0] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "buf-call: first argument (buf) must be an integer".into(),
        ));
    };
    if !is_callable(&args[1]) {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "buf-call: second argument (thunk) must be callable".into(),
        ));
    }
    let id = crate::steel::register_ref(args[1].clone())?;
    let fun = crate::script::ScriptFn::from_steel_ref(id);
    let out = crate::api::buffer::buf_call_fn(buf as i32, &fun)
        .map_err(|e| SteelErr::new(ErrorKind::Generic, e))?;
    crate::steel::object_to_steel(&out)
}

fn steel_win_call(
    ctx: &mut steel::steel_vm::VmCore<'_>,
    args: &[SteelVal],
) -> Option<Result<SteelVal, SteelErr>> {
    let _vm_guard = crate::steel::push_vm_core(ctx);
    Some(steel_win_call_inner(args))
}

fn steel_win_call_inner(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 2 {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "win-call: expected 2 arguments (win, thunk)".into(),
        ));
    }
    let SteelVal::IntV(win) = args[0] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "win-call: first argument (win) must be an integer".into(),
        ));
    };
    if !is_callable(&args[1]) {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "win-call: second argument (thunk) must be callable".into(),
        ));
    }
    let id = crate::steel::register_ref(args[1].clone())?;
    let fun = crate::script::ScriptFn::from_steel_ref(id);
    let out = crate::api::window::win_call_fn(win as i32, &fun)
        .map_err(|e| SteelErr::new(ErrorKind::Generic, e))?;
    crate::steel::object_to_steel(&out)
}

fn collect_write_bytes(content: &SteelVal) -> Result<Vec<u8>, SteelErr> {
    match content {
        SteelVal::StringV(s) => Ok(s.as_bytes().to_vec()),
        SteelVal::ByteVector(bv) => Ok(bv.to_vec()),
        SteelVal::ListV(list) => {
            let mut buf = Vec::new();
            for (i, item) in list.iter().enumerate() {
                if i > 0 {
                    buf.push(b'\n');
                }
                match item {
                    SteelVal::StringV(s) => buf.extend_from_slice(s.as_bytes()),
                    SteelVal::ByteVector(bv) => buf.extend_from_slice(&bv.to_vec()),
                    _ => {
                        return Err(SteelErr::new(
                            ErrorKind::TypeMismatch,
                            "fs-write-file: list elements must be strings or bytevectors".into(),
                        ));
                    }
                }
            }
            Ok(buf)
        }
        SteelVal::VectorV(vec) => {
            let mut buf = Vec::new();
            for (i, item) in vec.iter().enumerate() {
                if i > 0 {
                    buf.push(b'\n');
                }
                match item {
                    SteelVal::StringV(s) => buf.extend_from_slice(s.as_bytes()),
                    SteelVal::ByteVector(bv) => buf.extend_from_slice(&bv.to_vec()),
                    _ => {
                        return Err(SteelErr::new(
                            ErrorKind::TypeMismatch,
                            "fs-write-file: vector elements must be strings or bytevectors".into(),
                        ));
                    }
                }
            }
            Ok(buf)
        }
        SteelVal::MutableVector(mv) => {
            let items: Vec<SteelVal> = mv.borrow(|v| v.to_vec());
            let mut buf = Vec::new();
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    buf.push(b'\n');
                }
                match item {
                    SteelVal::StringV(s) => buf.extend_from_slice(s.as_bytes()),
                    SteelVal::ByteVector(bv) => buf.extend_from_slice(&bv.to_vec()),
                    _ => {
                        return Err(SteelErr::new(
                            ErrorKind::TypeMismatch,
                            "fs-write-file: vector elements must be strings or bytevectors".into(),
                        ));
                    }
                }
            }
            Ok(buf)
        }
        _ => Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "fs-write-file: content must be a string, bytevector, list, or vector".into(),
        )),
    }
}

fn steel_fs_write_file_raw(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let SteelVal::StringV(path) = &args[0] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "fs-write-file: first argument (path) must be a string".into(),
        ));
    };
    let bytes = collect_write_bytes(&args[1])?;
    std::fs::write(path.as_str(), &bytes)
        .map_err(|e| SteelErr::new(ErrorKind::Io, format!("fs-write-file: {e}")))?;
    Ok(SteelVal::IntV(0))
}

fn steel_fs_read_file_raw(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let SteelVal::StringV(path) = &args[0] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "fs-read-file: first argument (path) must be a string".into(),
        ));
    };
    let bytes = std::fs::read(path.as_str())
        .map_err(|e| SteelErr::new(ErrorKind::Io, format!("fs-read-file: {e}")))?;
    let s = match core::str::from_utf8(&bytes) {
        Ok(valid) => SteelString::from(valid),
        Err(_) => SteelString::from(String::from_utf8_lossy(&bytes).into_owned()),
    };
    Ok(SteelVal::StringV(s))
}

fn steel_fs_read_bytes_raw(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let SteelVal::StringV(path) = &args[0] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "fs-read-bytes: first argument (path) must be a string".into(),
        ));
    };
    let bytes = std::fs::read(path.as_str())
        .map_err(|e| SteelErr::new(ErrorKind::Io, format!("fs-read-bytes: {e}")))?;
    Ok(SteelVal::ByteVector(SteelByteVector::new(bytes)))
}

fn collect_find_names(val: &SteelVal) -> Result<Vec<String>, SteelErr> {
    match val {
        SteelVal::StringV(s) => Ok(vec![s.as_str().to_owned()]),
        SteelVal::ListV(list) => {
            let mut out = Vec::with_capacity(list.len());
            for item in list.iter() {
                let SteelVal::StringV(s) = item else {
                    return Err(SteelErr::new(
                        ErrorKind::TypeMismatch,
                        "fs-find-upward-raw: names list elements must be strings".into(),
                    ));
                };
                out.push(s.as_str().to_owned());
            }
            Ok(out)
        }
        SteelVal::VectorV(vec) => {
            let mut out = Vec::with_capacity(vec.len());
            for item in vec.iter() {
                let SteelVal::StringV(s) = item else {
                    return Err(SteelErr::new(
                        ErrorKind::TypeMismatch,
                        "fs-find-upward-raw: names vector elements must be strings".into(),
                    ));
                };
                out.push(s.as_str().to_owned());
            }
            Ok(out)
        }
        _ => Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "fs-find-upward-raw: names must be a string, list, or vector of strings".into(),
        )),
    }
}

fn steel_fs_find_upward_raw(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let names = collect_find_names(&args[0])?;
    let SteelVal::StringV(start_raw) = &args[1] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "fs-find-upward-raw: start path must be a string".into(),
        ));
    };
    let stop: Option<&str> = match &args[2] {
        SteelVal::BoolV(false) | SteelVal::Void => None,
        SteelVal::StringV(s) => Some(s.as_str()),
        _ => {
            return Err(SteelErr::new(
                ErrorKind::TypeMismatch,
                "fs-find-upward-raw: stop must be a string or #f".into(),
            ));
        }
    };
    let want_type: Option<&str> = match &args[3] {
        SteelVal::BoolV(false) | SteelVal::Void => None,
        SteelVal::StringV(s) => Some(s.as_str()),
        _ => {
            return Err(SteelErr::new(
                ErrorKind::TypeMismatch,
                "fs-find-upward-raw: type must be a string or #f".into(),
            ));
        }
    };
    let limit: Option<usize> = match &args[4] {
        SteelVal::BoolV(false) | SteelVal::Void => None,
        SteelVal::IntV(n) => Some((*n).max(0) as usize),
        SteelVal::NumV(f) => {
            if f.is_infinite() && f.is_sign_positive() {
                None
            } else if f.is_nan() || *f <= 0.0 {
                Some(0)
            } else {
                Some(*f as usize)
            }
        }
        _ => {
            return Err(SteelErr::new(
                ErrorKind::TypeMismatch,
                "fs-find-upward-raw: limit must be a number or #f".into(),
            ));
        }
    };

    if limit == Some(0) || names.is_empty() {
        return Ok(SteelVal::ListV(Vec::new().into()));
    }

    let mut cur = start_raw.as_str().to_owned();
    let mut found: Vec<SteelVal> = Vec::new();
    let mut candidate = String::with_capacity(cur.len() + 64);

    loop {
        for name in &names {
            if let Some(lim) = limit {
                if found.len() >= lim {
                    break;
                }
            }
            candidate.clear();
            let clean_name = name.trim_start_matches('/');
            if cur == "/" {
                candidate.push('/');
                candidate.push_str(clean_name);
            } else {
                candidate.push_str(&cur);
                candidate.push('/');
                candidate.push_str(clean_name);
            }
            if let Ok(meta) = std::fs::metadata(&candidate) {
                let ft = meta.file_type();
                let type_ok = match want_type {
                    None => true,
                    Some("file") => ft.is_file(),
                    Some("directory") => ft.is_dir(),
                    #[cfg(unix)]
                    Some("fifo") => {
                        use std::os::unix::fs::FileTypeExt;
                        ft.is_fifo()
                    }
                    #[cfg(unix)]
                    Some("socket") => {
                        use std::os::unix::fs::FileTypeExt;
                        ft.is_socket()
                    }
                    #[cfg(unix)]
                    Some("char") => {
                        use std::os::unix::fs::FileTypeExt;
                        ft.is_char_device()
                    }
                    #[cfg(unix)]
                    Some("block") => {
                        use std::os::unix::fs::FileTypeExt;
                        ft.is_block_device()
                    }
                    Some(_) => false,
                };
                if type_ok {
                    found.push(SteelVal::StringV(SteelString::from(candidate.as_str())));
                }
            }
        }
        if let Some(lim) = limit {
            if found.len() >= lim {
                break;
            }
        }
        match std::path::Path::new(&cur).parent() {
            Some(parent) => {
                let p = parent.to_string_lossy();
                if p.is_empty() || p.as_ref() == cur {
                    break;
                }
                if let Some(s) = stop {
                    if p.as_ref() == s {
                        break;
                    }
                }
                cur = p.into_owned();
            }
            None => break,
        }
    }

    Ok(SteelVal::ListV(found.into()))
}

pub(crate) fn build_util_module() -> BuiltInModule {
    let mut module = BuiltInModule::new("rvim/util");
    module.register_native_fn_definition(NativeFunctionDefinition {
        name: "glob-match",
        aliases: &[],
        func: BuiltInFunctionType::Reference(steel_glob_match),
        arity: Arity::Exact(2),
        doc: None,
        is_const: false,
        signature: None,
    });
    module.register_native_fn_definition(NativeFunctionDefinition {
        name: "inspect",
        aliases: &[],
        func: BuiltInFunctionType::Reference(steel_inspect),
        arity: Arity::Range(1, 2),
        doc: None,
        is_const: false,
        signature: None,
    });
    module.register_native_fn_definition(NativeFunctionDefinition {
        name: "buf-call",
        aliases: &["buf_call"],
        func: BuiltInFunctionType::Context(steel_buf_call),
        arity: Arity::Exact(2),
        doc: None,
        is_const: false,
        signature: None,
    });
    module.register_native_fn_definition(NativeFunctionDefinition {
        name: "win-call",
        aliases: &["win_call"],
        func: BuiltInFunctionType::Context(steel_win_call),
        arity: Arity::Exact(2),
        doc: None,
        is_const: false,
        signature: None,
    });
    module.register_native_fn_definition(NativeFunctionDefinition {
        name: "fs-write-file-raw",
        aliases: &[],
        func: BuiltInFunctionType::Reference(steel_fs_write_file_raw),
        arity: Arity::Exact(2),
        doc: None,
        is_const: false,
        signature: None,
    });
    module.register_native_fn_definition(NativeFunctionDefinition {
        name: "fs-read-file-raw",
        aliases: &[],
        func: BuiltInFunctionType::Reference(steel_fs_read_file_raw),
        arity: Arity::Exact(1),
        doc: None,
        is_const: false,
        signature: None,
    });
    module.register_native_fn_definition(NativeFunctionDefinition {
        name: "fs-read-bytes-raw",
        aliases: &[],
        func: BuiltInFunctionType::Reference(steel_fs_read_bytes_raw),
        arity: Arity::Exact(1),
        doc: None,
        is_const: false,
        signature: None,
    });
    module.register_native_fn_definition(NativeFunctionDefinition {
        name: "fs-find-upward-raw",
        aliases: &[],
        func: BuiltInFunctionType::Reference(steel_fs_find_upward_raw),
        arity: Arity::Exact(5),
        doc: None,
        is_const: false,
        signature: None,
    });
    module.register_native_fn_definition(NativeFunctionDefinition {
        name: "fs-rm-raw",
        aliases: &[],
        func: BuiltInFunctionType::Reference(steel_fs_rm_raw),
        arity: Arity::Exact(3),
        doc: None,
        is_const: false,
        signature: None,
    });
    module
}

fn steel_fs_rm_raw(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let [path_val, recursive_val, force_val] = args else {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "fs-rm-raw: expected 3 arguments (path recursive force)".into(),
        ));
    };
    let SteelVal::StringV(path_s) = path_val else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "fs-rm-raw: path must be a string".into(),
        ));
    };
    let recursive = !matches!(recursive_val, SteelVal::BoolV(false) | SteelVal::Void);
    let force = !matches!(force_val, SteelVal::BoolV(false) | SteelVal::Void);
    let path = std::path::Path::new(path_s.as_str());

    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if force && e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(SteelVal::Void);
        }
        Err(e) => {
            return Err(SteelErr::new(
                ErrorKind::Generic,
                format!("fs/rm: {path_s}: {e}"),
            ));
        }
    };

    let res = if meta.is_dir() {
        if recursive {
            std::fs::remove_dir_all(path)
        } else if !force {
            return Err(SteelErr::new(
                ErrorKind::Generic,
                format!("{path_s} is a directory"),
            ));
        } else {
            std::fs::remove_dir(path)
        }
    } else {
        std::fs::remove_file(path)
    };

    match res {
        Ok(()) => Ok(SteelVal::Void),
        Err(e) if force && e.kind() == std::io::ErrorKind::NotFound => Ok(SteelVal::Void),
        Err(e) => Err(SteelErr::new(
            ErrorKind::Generic,
            format!("fs/rm: {path_s}: {e}"),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob_match_covers_lsp_317_patterns() {
        assert!(glob_match("*.rs", "main.rs"));
        assert!(!glob_match("*.rs", "src/main.rs"));
        assert!(glob_match("**/*.rs", "main.rs"));
        assert!(glob_match("**/*.rs", "a/b/c/main.rs"));
        assert!(glob_match("src/**/[a-z]?.{rs,toml}", "src/ab.rs"));
        assert!(glob_match("src/**/[a-z]?.{rs,toml}", "src/x/y/z1.toml"));
        assert!(!glob_match("src/**/[a-z]?.{rs,toml}", "src/1a.rs"));
        assert!(glob_match("[!0-9].txt", "a.txt"));
        assert!(!glob_match("[!0-9].txt", "5.txt"));
        assert!(glob_match("a/{b,{c,d}}.lua", "a/d.lua"));
    }

    #[test]
    fn inspect_object_matches_vim_inspect_format() {
        assert_eq!(inspect_object(&Object::Nil), "vim.NIL");
        assert_eq!(inspect_object(&Object::Bool(true)), "true");
        assert_eq!(inspect_object(&Object::Int(42)), "42");
        assert_eq!(
            inspect_object(&Object::Str("a\"b\nc".to_owned())),
            "\"a\\\"b\\nc\""
        );
        assert_eq!(inspect_object(&Object::Array(vec![])), "{}");
        assert_eq!(
            inspect_object(&Object::Array(vec![Object::Int(1), Object::Int(2)])),
            "{ 1, 2 }"
        );
        let d = Object::Dict(vec![
            ("b-key".to_owned(), Object::Nil),
            ("alpha".to_owned(), Object::Int(7)),
        ]);
        assert_eq!(
            inspect_object(&d),
            "{\n  alpha = 7,\n  [\"b-key\"] = vim.NIL\n}"
        );
        assert_eq!(
            inspect_object_with_opts(&d, " ", ""),
            "{ alpha = 7, [\"b-key\"] = vim.NIL }"
        );
    }

    #[test]
    fn fs_write_and_read_raw_are_byte_safe_for_nul_and_non_utf8() {
        let dir = std::env::temp_dir();
        let nul_path = dir.join(format!("reovim_fs_nul_{}.bin", std::process::id()));
        let bin_path = dir.join(format!("reovim_fs_nonutf8_{}.bin", std::process::id()));

        let nul_payload = "src/a.rs\0src/b.rs\0";
        steel_fs_write_file_raw(&[
            SteelVal::StringV(nul_path.to_string_lossy().as_ref().into()),
            SteelVal::StringV(nul_payload.into()),
        ])
        .expect("write NUL string");
        assert_eq!(std::fs::read(&nul_path).unwrap(), nul_payload.as_bytes());
        let read_back = steel_fs_read_file_raw(&[SteelVal::StringV(
            nul_path.to_string_lossy().as_ref().into(),
        )])
        .expect("read NUL string");
        assert_eq!(read_back, SteelVal::StringV(nul_payload.into()));

        let raw_non_utf8: Vec<u8> = vec![0xff, 0x00, 0xfe, b'\n', 0x80, 0x00];
        steel_fs_write_file_raw(&[
            SteelVal::StringV(bin_path.to_string_lossy().as_ref().into()),
            SteelVal::ByteVector(SteelByteVector::new(raw_non_utf8.clone())),
        ])
        .expect("write non-UTF-8 bytevector");
        assert_eq!(std::fs::read(&bin_path).unwrap(), raw_non_utf8);
        let bv_back = steel_fs_read_bytes_raw(&[SteelVal::StringV(
            bin_path.to_string_lossy().as_ref().into(),
        )])
        .expect("read non-UTF-8 bytevector");
        let SteelVal::ByteVector(bv) = bv_back else {
            panic!("expected ByteVector");
        };
        assert_eq!(bv.to_vec(), raw_non_utf8);

        let _ = std::fs::remove_file(&nul_path);
        let _ = std::fs::remove_file(&bin_path);
    }

    #[test]
    fn fs_find_upward_raw_matches_markers_stop_type_and_limit() {
        let base = std::env::temp_dir().join(format!("reovim_fs_find_up_{}", std::process::id()));
        let nested = base.join("a/b/c");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&nested).unwrap();
        let top_marker = base.join("Cargo.toml");
        let mid_dir_marker = base.join("a/Cargo.toml");
        let mid_file_marker = base.join("a/Makefile");
        std::fs::write(&top_marker, "").unwrap();
        std::fs::create_dir_all(&mid_dir_marker).unwrap();
        std::fs::write(&mid_file_marker, "").unwrap();

        let names = SteelVal::ListV(
            vec![
                SteelVal::StringV("Cargo.toml".into()),
                SteelVal::StringV("Makefile".into()),
            ]
            .into(),
        );
        // type="file" skips directory a/Cargo.toml and hits a/Makefile first.
        let res = steel_fs_find_upward_raw(&[
            names.clone(),
            SteelVal::StringV(nested.to_string_lossy().as_ref().into()),
            SteelVal::BoolV(false),
            SteelVal::StringV("file".into()),
            SteelVal::IntV(1),
        ])
        .unwrap();
        let SteelVal::ListV(list) = res else {
            panic!("expected list");
        };
        assert_eq!(list.len(), 1);
        assert_eq!(
            list.first().unwrap(),
            &SteelVal::StringV(mid_file_marker.to_string_lossy().as_ref().into())
        );

        // stop=base/a prevents reaching a/Makefile and base/Cargo.toml.
        let stopped = steel_fs_find_upward_raw(&[
            names,
            SteelVal::StringV(nested.to_string_lossy().as_ref().into()),
            SteelVal::StringV(base.join("a").to_string_lossy().as_ref().into()),
            SteelVal::StringV("file".into()),
            SteelVal::IntV(1),
        ])
        .unwrap();
        let SteelVal::ListV(stopped_list) = stopped else {
            panic!("expected list");
        };
        assert!(stopped_list.is_empty());

        let _ = std::fs::remove_dir_all(&base);
    }
}
