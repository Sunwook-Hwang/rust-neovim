//! Steel bindings for `rvim/stdlib-native`.
//!
//! Exposes pure-Rust runtime plugins (`snippet`, `ui_open`, `osc52`,
//! `comment`, `version`) as a Steel `BuiltInModule`. Every entry point catches
//! panics so no unwind crosses an `extern "C"` boundary.

use std::panic::{self, AssertUnwindSafe};
use std::process::{Command, Stdio};

use steel::gc::Gc;
use steel::rerrs::ErrorKind;
use steel::rvals::{FromSteelVal, SteelHashMap, SteelVector};
use steel::steel_vm::builtin::{Arity, BuiltInModule};
use steel::{HashMap, SteelErr, SteelVal};

use super::snippet_session::{
    clear_snippet_editor_session, expand_snippet_session, jump_snippet_session,
};
pub(crate) use super::snippet_session::{snippet_is_active, snippet_jump_in_editor};
use super::{comment, editorconfig, osc52, snippet, ui_open, version};

fn guard<T, F: FnOnce() -> Result<T, SteelErr>>(f: F) -> Result<T, SteelErr> {
    match panic::catch_unwind(AssertUnwindSafe(f)) {
        Ok(res) => res,
        Err(payload) => {
            let msg = payload
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                .unwrap_or("panic in rvim/stdlib-native builtin");
            Err(SteelErr::new(ErrorKind::Generic, msg.to_string()))
        }
    }
}

fn type_err(msg: impl Into<String>) -> SteelErr {
    SteelErr::new(ErrorKind::TypeMismatch, msg.into())
}

fn generic_err(msg: impl Into<String>) -> SteelErr {
    SteelErr::new(ErrorKind::Generic, msg.into())
}

fn make_hash(entries: impl IntoIterator<Item = (&'static str, SteelVal)>) -> SteelVal {
    let mut map = HashMap::new();
    for (k, v) in entries {
        map.insert(SteelVal::StringV(k.into()), v);
    }
    SteelVal::HashMapV(SteelHashMap::from(Gc::new(map)))
}

fn make_string_vec(items: impl IntoIterator<Item = String>) -> SteelVal {
    SteelVal::VectorV(SteelVector::from_iter(
        items.into_iter().map(|s| SteelVal::StringV(s.into())),
    ))
}

fn expect_string(val: Option<&SteelVal>, context: &str) -> Result<String, SteelErr> {
    match val {
        Some(SteelVal::StringV(s) | SteelVal::SymbolV(s)) => Ok(s.to_string()),
        _ => Err(type_err(format!("{context} expects a string"))),
    }
}

fn expect_string_seq(val: Option<&SteelVal>, context: &str) -> Result<Vec<String>, SteelErr> {
    let Some(val) = val else {
        return Err(type_err(format!(
            "{context} expects a vector or list of strings"
        )));
    };
    let items = match val {
        SteelVal::VectorV(v) => v.iter().cloned().collect::<Vec<_>>(),
        SteelVal::ListV(l) => l.iter().cloned().collect::<Vec<_>>(),
        SteelVal::MutableVector(mv) => mv.get(),
        other => Vec::<SteelVal>::from_steelval(other)
            .map_err(|_| type_err(format!("{context} expects a vector or list of strings")))?,
    };
    items
        .into_iter()
        .map(|v| match v {
            SteelVal::StringV(s) => Ok(s.to_string()),
            _ => Err(type_err(format!("{context} expects strings"))),
        })
        .collect()
}

fn hash_key_str(k: &SteelVal) -> Option<&str> {
    match k {
        SteelVal::StringV(s) | SteelVal::SymbolV(s) => Some(s.as_str()),
        _ => None,
    }
}

fn span_to_hash(span: &snippet::SnippetSpan, text: Option<String>) -> SteelVal {
    let mut entries = Vec::with_capacity(8);
    if let Some(t) = text {
        entries.push(("text", SteelVal::StringV(t.into())));
    }
    entries.push(("index", SteelVal::IntV(span.index as isize)));
    entries.push(("start", SteelVal::IntV(span.start_byte as isize)));
    entries.push(("end", SteelVal::IntV(span.end_byte as isize)));
    entries.push(("start_row", SteelVal::IntV(span.start_row as isize)));
    entries.push(("start_col", SteelVal::IntV(span.start_col as isize)));
    entries.push(("end_row", SteelVal::IntV(span.end_row as isize)));
    entries.push(("end_col", SteelVal::IntV(span.end_col as isize)));
    make_hash(entries)
}

fn snippet_expand(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let input = expect_string(args.first(), "snippet-expand")?;
        let row = match args.get(1) {
            Some(SteelVal::IntV(n)) => (*n).max(0) as usize,
            Some(SteelVal::Void) | None => 0,
            _ => return Err(type_err("snippet-expand row must be an integer")),
        };
        let col = match args.get(2) {
            Some(SteelVal::IntV(n)) => (*n).max(0) as usize,
            Some(SteelVal::Void) | None => 0,
            _ => return Err(type_err("snippet-expand col must be an integer")),
        };
        let (text, span) = expand_snippet_session(&input, row, col).map_err(generic_err)?;
        Ok(span_to_hash(&span, Some(text)))
    })
}

fn snippet_active(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let direction = match args.first() {
            Some(SteelVal::IntV(n)) => Some(*n as i32),
            Some(SteelVal::HashMapV(map)) => {
                let mut dir = None;
                for (k, v) in map.iter() {
                    if hash_key_str(k) == Some("direction")
                        && !matches!(v, SteelVal::Void | SteelVal::BoolV(false))
                    {
                        match v {
                            SteelVal::IntV(n) => dir = Some(*n as i32),
                            _ => {
                                return Err(type_err(
                                    "snippet-active? filter.direction must be an integer",
                                ));
                            }
                        }
                    }
                }
                dir
            }
            Some(SteelVal::Void) | Some(SteelVal::BoolV(false)) | None => None,
            _ => {
                return Err(type_err(
                    "snippet-active? direction must be an integer or filter hash",
                ));
            }
        };
        Ok(SteelVal::BoolV(snippet_is_active(direction)))
    })
}

fn snippet_jump(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let direction = match args.first() {
            Some(SteelVal::IntV(n)) => *n as i32,
            _ => return Err(type_err("snippet-jump direction must be an integer")),
        };
        match jump_snippet_session(direction).map_err(generic_err)? {
            Some(span) => Ok(span_to_hash(&span, None)),
            None => Ok(SteelVal::BoolV(false)),
        }
    })
}

fn snippet_stop(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        clear_snippet_editor_session();
        Ok(SteelVal::BoolV(true))
    })
}

fn parse_open_opts(val: Option<&SteelVal>) -> Result<ui_open::OpenOpts, SteelErr> {
    let Some(val) = val else {
        return Ok(ui_open::OpenOpts::default());
    };
    if matches!(val, SteelVal::Void | SteelVal::BoolV(false)) {
        return Ok(ui_open::OpenOpts::default());
    }
    let SteelVal::HashMapV(map) = val else {
        return Err(type_err("ui-open opts must be a hash map"));
    };
    let mut opts = ui_open::OpenOpts::default();
    for (k, v) in map.iter() {
        if hash_key_str(k) == Some("cmd") && !matches!(v, SteelVal::Void | SteelVal::BoolV(false)) {
            opts.cmd = Some(expect_string_seq(Some(v), "ui-open opts.cmd")?);
        }
    }
    Ok(opts)
}

fn ui_open_cmd(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let path = expect_string(args.first(), "ui-open-cmd")?;
        let opts = parse_open_opts(args.get(1))?;
        let cmd = ui_open::open_command_for_host(&path, &opts).map_err(generic_err)?;
        Ok(make_string_vec(cmd.argv))
    })
}

fn ui_open_exec(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let path = expect_string(args.first(), "ui-open")?;
        let opts = parse_open_opts(args.get(1))?;
        let cmd = ui_open::open_command_for_host(&path, &opts).map_err(generic_err)?;
        let Some((program, rest)) = cmd.argv.split_first() else {
            return Err(generic_err("ui-open: resolved command is empty"));
        };
        let mut proc = Command::new(program);
        proc.args(rest).stdin(Stdio::null());
        if cmd.suppress_stdio || cmd.detach {
            proc.stdout(Stdio::null()).stderr(Stdio::null());
        }
        proc.spawn()
            .map_err(|e| generic_err(format!("ui-open failed to spawn `{program}`: {e}")))?;
        Ok(SteelVal::BoolV(true))
    })
}

fn ui_get_urls(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let line = expect_string(args.first(), "ui-get-urls")?;
        let urls = ui_open::extract_urls_from_line(&line)
            .into_iter()
            .map(|m| m.url);
        Ok(make_string_vec(urls))
    })
}

fn osc52_copy_sequence(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let reg = expect_string(args.first(), "osc52-copy-sequence")?;
        let lines = expect_string_seq(args.get(1), "osc52-copy-sequence")?;
        let target = osc52::ClipboardTarget::from_register(&reg);
        let text = lines.join("\n");
        Ok(SteelVal::StringV(
            osc52::build_copy_sequence(target, &text).into(),
        ))
    })
}

fn osc52_parse_paste(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let response = expect_string(args.first(), "osc52-parse-paste")?;
        match osc52::parse_paste_response(&response) {
            Some(text) => Ok(make_string_vec(text.split('\n').map(str::to_string))),
            None => Ok(SteelVal::BoolV(false)),
        }
    })
}

fn osc52_send(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let sequence = expect_string(args.first(), "osc52-send")?;
        let nul = format!("{sequence}\0");
        let content = crate::decoration::ApiString {
            data: nul.as_ptr().cast_mut(),
            size: sequence.len(),
        };
        let mut err = crate::decoration::ApiError {
            kind: -1,
            message: core::ptr::null_mut(),
        };
        // SAFETY: `content` points to a NUL-terminated buffer live across `nvim_ui_send`;
        // `err` is locally owned.
        unsafe {
            crate::api::ui::nvim_ui_send(u64::MAX - 1, content, &raw mut err);
        }
        if err.kind != -1 {
            let msg = if err.message.is_null() {
                "osc52-send: nvim_ui_send failed".to_owned()
            } else {
                // SAFETY: `err.message` is a NUL-terminated C string from `nvim_ui_send`.
                unsafe { core::ffi::CStr::from_ptr(err.message.cast()) }
                    .to_string_lossy()
                    .into_owned()
            };
            return Err(generic_err(msg));
        }
        Ok(SteelVal::Void)
    })
}

fn osc52_da1_supports(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let seq = expect_string(args.first(), "osc52-da1-supports?")?;
        match osc52::da1_supports_osc52(&seq) {
            Some(v) => Ok(SteelVal::BoolV(v)),
            None => Ok(SteelVal::Void),
        }
    })
}

fn osc52_xtgettcap_ms_supports(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let seq = expect_string(args.first(), "osc52-xtgettcap-ms-supports?")?;
        match osc52::xtgettcap_ms_supports_osc52(&seq) {
            Some(v) => Ok(SteelVal::BoolV(v)),
            None => Ok(SteelVal::Void),
        }
    })
}

fn editorconfig_resolve(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let path = expect_string(args.first(), "editorconfig-resolve")?;
        let (props, root) = editorconfig::resolve_for_path_with_root(std::path::Path::new(&path));
        let mut map = HashMap::new();
        for (k, v) in props {
            map.insert(SteelVal::StringV(k.into()), SteelVal::StringV(v.into()));
        }
        if let Some(root) = root {
            map.insert(SteelVal::StringV("root".into()), SteelVal::BoolV(root));
        }
        Ok(SteelVal::HashMapV(SteelHashMap::from(Gc::new(map))))
    })
}

fn comment_toggle_lines(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let cs = expect_string(args.first(), "comment-toggle-lines")?;
        let lines = expect_string_seq(args.get(1), "comment-toggle-lines")?;
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        let toggled = comment::toggle_lines_with_commentstring(&refs, &cs)
            .map_err(|e| generic_err(e.to_string()))?;
        Ok(make_string_vec(toggled))
    })
}

fn version_parse(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let s = expect_string(args.first(), "version-parse")?;
        Ok(version_hash(version::parse(&s)))
    })
}

fn version_parse_strict(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let s = expect_string(args.first(), "version-parse-strict")?;
        Ok(version_hash(version::parse_with_opts(
            &s,
            version::ParseOpts { strict: true },
        )))
    })
}

fn version_hash(parsed: Option<version::Version>) -> SteelVal {
    match parsed {
        Some(v) => {
            let mut entries = vec![
                ("major", SteelVal::IntV(v.major as isize)),
                ("minor", SteelVal::IntV(v.minor as isize)),
                ("patch", SteelVal::IntV(v.patch as isize)),
            ];
            if let Some(pre) = v.prerelease {
                entries.push(("prerelease", SteelVal::StringV(pre.into())));
            }
            if let Some(build) = v.build {
                entries.push(("build", SteelVal::StringV(build.into())));
            }
            make_hash(entries)
        }
        None => SteelVal::BoolV(false),
    }
}

fn parse_version_pair(a: &str, b: &str) -> Result<(version::Version, version::Version), SteelErr> {
    let va = version::parse(a).ok_or_else(|| generic_err(format!("invalid version: {a:?}")))?;
    let vb = version::parse(b).ok_or_else(|| generic_err(format!("invalid version: {b:?}")))?;
    Ok((va, vb))
}

fn version_lt(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let a = expect_string(args.first(), "version-lt")?;
        let b = expect_string(args.get(1), "version-lt")?;
        let (va, vb) = parse_version_pair(&a, &b)?;
        Ok(SteelVal::BoolV(version::lt(&va, &vb)))
    })
}

fn version_eq(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let a = expect_string(args.first(), "version-eq")?;
        let b = expect_string(args.get(1), "version-eq")?;
        let (va, vb) = parse_version_pair(&a, &b)?;
        Ok(SteelVal::BoolV(version::eq(&va, &vb)))
    })
}

fn version_gt(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let a = expect_string(args.first(), "version-gt")?;
        let b = expect_string(args.get(1), "version-gt")?;
        let (va, vb) = parse_version_pair(&a, &b)?;
        Ok(SteelVal::BoolV(version::gt(&va, &vb)))
    })
}

fn man_open_page(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let count = match args.first() {
            Some(SteelVal::IntV(n)) => *n as i64,
            _ => -1,
        };
        let mods = match args.get(1) {
            Some(SteelVal::StringV(s)) => s.as_str().to_string(),
            _ => String::new(),
        };
        let fargs = match args.get(2) {
            Some(SteelVal::ListV(list)) => list
                .iter()
                .filter_map(|v| match v {
                    SteelVal::StringV(s) => Some(s.as_str().to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            Some(SteelVal::VectorV(vec)) => vec
                .iter()
                .filter_map(|v| match v {
                    SteelVal::StringV(s) => Some(s.as_str().to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        match crate::runtime_rs::man::open_page(count, &mods, &fargs) {
            Ok(()) => Ok(SteelVal::StringV("".into())),
            Err(e) => Ok(SteelVal::StringV(e.into())),
        }
    })
}

fn man_read_page(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let ref_str = expect_string(args.first(), "man-read-page")?;
        match crate::runtime_rs::man::read_page(&ref_str) {
            Ok(()) => Ok(SteelVal::StringV("".into())),
            Err(e) => Ok(SteelVal::StringV(e.into())),
        }
    })
}

fn man_refresh_page(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| match crate::runtime_rs::man::refresh_page() {
        Ok(()) => Ok(SteelVal::StringV("".into())),
        Err(e) => Ok(SteelVal::StringV(e.into())),
    })
}

fn man_init_pager(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| match crate::runtime_rs::man::init_pager() {
        Ok(()) => Ok(SteelVal::StringV("".into())),
        Err(e) => Ok(SteelVal::StringV(e.into())),
    })
}

fn man_show_toc(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let _ = crate::runtime_rs::man::show_toc();
        Ok(SteelVal::Void)
    })
}

fn man_register_autocmds(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let _ = crate::runtime_rs::man::register_autocmds();
        Ok(SteelVal::Void)
    })
}

/// Builds the `rvim/stdlib-native` Steel `BuiltInModule`.
pub(crate) fn module() -> BuiltInModule {
    type NativeFn = fn(&[SteelVal]) -> Result<SteelVal, SteelErr>;
    const FUNCS: &[(&str, NativeFn, Arity)] = &[
        ("snippet-expand", snippet_expand, Arity::Range(1, 3)),
        ("snippet-active?", snippet_active, Arity::Range(0, 1)),
        ("snippet-jump", snippet_jump, Arity::Exact(1)),
        ("snippet-stop", snippet_stop, Arity::Exact(0)),
        ("ui-open-cmd", ui_open_cmd, Arity::Range(1, 2)),
        ("ui-open", ui_open_exec, Arity::Range(1, 2)),
        ("ui-get-urls", ui_get_urls, Arity::Exact(1)),
        ("osc52-copy-sequence", osc52_copy_sequence, Arity::Exact(2)),
        ("osc52-parse-paste", osc52_parse_paste, Arity::Exact(1)),
        ("osc52-send", osc52_send, Arity::Exact(1)),
        ("osc52-da1-supports?", osc52_da1_supports, Arity::Exact(1)),
        (
            "osc52-xtgettcap-ms-supports?",
            osc52_xtgettcap_ms_supports,
            Arity::Exact(1),
        ),
        (
            "editorconfig-resolve",
            editorconfig_resolve,
            Arity::Exact(1),
        ),
        ("man-open-page", man_open_page, Arity::Range(0, 3)),
        ("man-read-page", man_read_page, Arity::Exact(1)),
        ("man-refresh-page", man_refresh_page, Arity::Exact(0)),
        ("man-init-pager", man_init_pager, Arity::Exact(0)),
        ("man-show-toc", man_show_toc, Arity::Exact(0)),
        (
            "man-register-autocmds",
            man_register_autocmds,
            Arity::Exact(0),
        ),
        (
            "comment-toggle-lines",
            comment_toggle_lines,
            Arity::Exact(2),
        ),
        ("version-parse", version_parse, Arity::Exact(1)),
        (
            "version-parse-strict",
            version_parse_strict,
            Arity::Exact(1),
        ),
        ("version-lt", version_lt, Arity::Exact(2)),
        ("version-eq", version_eq, Arity::Exact(2)),
        ("version-gt", version_gt, Arity::Exact(2)),
    ];
    let mut m = BuiltInModule::new("rvim/stdlib-native");
    crate::steel::api::register_reference_fns(&mut m, FUNCS);
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use steel::steel_vm::engine::Engine;

    fn vm() -> Engine {
        let mut engine = Engine::new();
        engine.register_module(module());
        engine
    }

    #[test]
    fn snippet_lifecycle_in_steel() {
        let mut engine = vm();
        let res = engine
            .run(
                r#"
                (require-builtin rvim/stdlib-native)
                (snippet-stop)
                (define before (snippet-active?))
                (define expanded (snippet-expand "fn ${1:name}(${2:arg}) { $0 }" 1 0))
                (define active-after (snippet-active?))
                (define can-fwd (snippet-active? 1))
                (define jump1 (snippet-jump 1))
                (define jump0 (snippet-jump 1))
                (define active-end (snippet-active?))
                (list
                  before
                  (hash-get expanded "text")
                  (hash-get expanded "start")
                  (hash-get expanded "end")
                  active-after
                  can-fwd
                  (hash-get jump1 "index")
                  (hash-get jump0 "index")
                  active-end)
                "#,
            )
            .expect("snippet lifecycle failed");
        assert_eq!(
            format!("{:?}", res.last().unwrap()),
            r#"'(#false "fn name(arg) {  }" 3 7 #true #true 2 0 #false)"#
        );
    }

    #[test]
    fn ui_open_cmd_and_get_urls_in_steel() {
        let mut engine = vm();
        let res = engine
            .run(
                r#"
                (require-builtin rvim/stdlib-native)
                (define cmd (ui-open-cmd "https://neovim.io/" (hash "cmd" (vector "echo" "--open"))))
                (define urls (ui-get-urls "See (https://neovim.io/doc/) and mailto:dev@neovim.io."))
                (list cmd urls)
                "#,
            )
            .expect("ui-open/get-urls failed");
        assert_eq!(
            format!("{:?}", res.last().unwrap()),
            r#"'(#("echo" "--open" "https://neovim.io/") #("https://neovim.io/doc/" "mailto:dev@neovim.io"))"#
        );
    }

    #[test]
    fn osc52_copy_and_paste_in_steel() {
        let mut engine = vm();
        let res = engine
            .run(
                r#"
                (require-builtin rvim/stdlib-native)
                (define seq (osc52-copy-sequence "+" (vector "hello" "world")))
                (define parsed (osc52-parse-paste seq))
                (define bad (osc52-parse-paste "not-osc52"))
                (list seq parsed bad)
                "#,
            )
            .expect("osc52 roundtrip failed");
        assert_eq!(
            format!("{:?}", res.last().unwrap()),
            r#"'("\u{1b}]52;c;aGVsbG8Kd29ybGQ=\u{1b}\\" #("hello" "world") #false)"#
        );
    }

    #[test]
    fn comment_toggle_lines_in_steel() {
        let mut engine = vm();
        let res = engine
            .run(
                r#"
                (require-builtin rvim/stdlib-native)
                (define commented (comment-toggle-lines "// %s" (list "  let a = 1;" "  let b = 2;")))
                (define uncommented (comment-toggle-lines "// %s" commented))
                (list commented uncommented)
                "#,
            )
            .expect("comment-toggle-lines failed");
        assert_eq!(
            format!("{:?}", res.last().unwrap()),
            r#"'(#("  // let a = 1;" "  // let b = 2;") #("  let a = 1;" "  let b = 2;"))"#
        );
    }

    #[test]
    fn version_parse_and_comparisons_in_steel() {
        let mut engine = vm();
        let res = engine
            .run(
                r#"
                (require-builtin rvim/stdlib-native)
                (define v (version-parse "v1.2.3-rc1+build.9"))
                (list
                  (hash-get v "major")
                  (hash-get v "minor")
                  (hash-get v "patch")
                  (version-parse "no-digits")
                  (version-parse-strict "1.0")
                  (hash-get (version-parse-strict "1.2.3") "patch")
                  (version-lt "1.0.0-alpha" "1.0.0")
                  (version-eq "1.0.0+a" "1.0.0+b")
                  (version-gt "2.0.0" "1.9.9"))
                "#,
            )
            .expect("version functions failed");
        assert_eq!(
            format!("{:?}", res.last().unwrap()),
            r#"'(1 2 3 #false #false 3 #true #true #true)"#
        );
    }

    #[test]
    fn native_string_fns_accept_symbol_args() {
        let mut engine = vm();
        let res = engine
            .run(
                r#"
                (require-builtin rvim/stdlib-native)
                (list
                  (hash-get (version-parse 'v1.2.3) "minor")
                  (version-lt 'v1.0.0 'v2.0.0)
                  (ui-get-urls 'https://example.com))
                "#,
            )
            .expect("symbol args failed");
        assert_eq!(
            format!("{:?}", res.last().unwrap()),
            r#"'(2 #true #("https://example.com"))"#
        );
    }
}
