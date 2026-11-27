//! Steel bindings for `rvim/stdlib-native`.
//!
//! Exposes pure-Rust runtime plugins (`snippet`, `ui_open`, `osc52`,
//! `comment`, `version`) as a Steel `BuiltInModule`. Every entry point catches
//! panics so no unwind crosses an `extern "C"` boundary.

use std::cell::RefCell;
use std::panic::{self, AssertUnwindSafe};
use std::process::{Command, Stdio};

use steel::gc::Gc;
use steel::rerrs::ErrorKind;
use steel::rvals::{FromSteelVal, SteelHashMap, SteelVector};
use steel::steel_vm::builtin::{Arity, BuiltInModule};
use steel::steel_vm::register_fn::RegisterFn;
use steel::{HashMap, SteelErr, SteelVal};

use super::{comment, editorconfig, osc52, snippet, ui_open, version};

thread_local! {
    static SNIPPET_SESSION: RefCell<snippet::SnippetSession> =
        RefCell::new(snippet::SnippetSession::new());
}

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
        Some(SteelVal::StringV(s)) => Ok(s.to_string()),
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
        let env = snippet::SnippetEnv::new();
        let (text, span) = SNIPPET_SESSION
            .with(|cell| cell.borrow_mut().expand(&input, row, col, &env))
            .map_err(|e| generic_err(e.to_string()))?;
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
        let active = SNIPPET_SESSION.with(|cell| cell.borrow().active(direction));
        Ok(SteelVal::BoolV(active))
    })
}

fn snippet_jump(direction: isize) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let res = SNIPPET_SESSION.with(|cell| cell.borrow_mut().jump(direction as i32));
        Ok(match res {
            Some(span) => span_to_hash(&span, None),
            None => SteelVal::BoolV(false),
        })
    })
}

fn snippet_stop() -> Result<SteelVal, SteelErr> {
    guard(|| {
        SNIPPET_SESSION.with(|cell| cell.borrow_mut().stop());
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

fn ui_get_urls(line: String) -> Result<SteelVal, SteelErr> {
    guard(|| {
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

fn osc52_parse_paste(response: String) -> Result<SteelVal, SteelErr> {
    guard(|| match osc52::parse_paste_response(&response) {
        Some(text) => Ok(make_string_vec(text.split('\n').map(str::to_string))),
        None => Ok(SteelVal::BoolV(false)),
    })
}

fn osc52_send(sequence: String) -> Result<SteelVal, SteelErr> {
    guard(|| {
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

fn osc52_da1_supports(seq: String) -> Result<SteelVal, SteelErr> {
    guard(|| match osc52::da1_supports_osc52(&seq) {
        Some(v) => Ok(SteelVal::BoolV(v)),
        None => Ok(SteelVal::Void),
    })
}

fn osc52_xtgettcap_ms_supports(seq: String) -> Result<SteelVal, SteelErr> {
    guard(|| match osc52::xtgettcap_ms_supports_osc52(&seq) {
        Some(v) => Ok(SteelVal::BoolV(v)),
        None => Ok(SteelVal::Void),
    })
}

fn editorconfig_resolve(path: String) -> Result<SteelVal, SteelErr> {
    guard(|| {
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

fn version_parse(s: String) -> Result<SteelVal, SteelErr> {
    guard(|| Ok(version_hash(version::parse(&s))))
}

fn version_parse_strict(s: String) -> Result<SteelVal, SteelErr> {
    guard(|| {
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

fn version_lt(a: String, b: String) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let (va, vb) = parse_version_pair(&a, &b)?;
        Ok(SteelVal::BoolV(version::lt(&va, &vb)))
    })
}

fn version_eq(a: String, b: String) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let (va, vb) = parse_version_pair(&a, &b)?;
        Ok(SteelVal::BoolV(version::eq(&va, &vb)))
    })
}

fn version_gt(a: String, b: String) -> Result<SteelVal, SteelErr> {
    guard(|| {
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

fn man_read_page(ref_str: String) -> Result<SteelVal, SteelErr> {
    guard(|| match crate::runtime_rs::man::read_page(&ref_str) {
        Ok(()) => Ok(SteelVal::StringV("".into())),
        Err(e) => Ok(SteelVal::StringV(e.into())),
    })
}

fn man_refresh_page() -> Result<SteelVal, SteelErr> {
    guard(|| match crate::runtime_rs::man::refresh_page() {
        Ok(()) => Ok(SteelVal::StringV("".into())),
        Err(e) => Ok(SteelVal::StringV(e.into())),
    })
}

fn man_init_pager() -> Result<SteelVal, SteelErr> {
    guard(|| match crate::runtime_rs::man::init_pager() {
        Ok(()) => Ok(SteelVal::StringV("".into())),
        Err(e) => Ok(SteelVal::StringV(e.into())),
    })
}

fn man_show_toc() -> Result<SteelVal, SteelErr> {
    guard(|| {
        let _ = crate::runtime_rs::man::show_toc();
        Ok(SteelVal::Void)
    })
}

fn man_register_autocmds() -> Result<SteelVal, SteelErr> {
    guard(|| {
        let _ = crate::runtime_rs::man::register_autocmds();
        Ok(SteelVal::Void)
    })
}

/// Builds the `rvim/stdlib-native` Steel `BuiltInModule`.
pub(crate) fn module() -> BuiltInModule {
    let mut m = BuiltInModule::new("rvim/stdlib-native");
    m.register_native_fn("snippet-expand", snippet_expand, Arity::Range(1, 3));
    m.register_native_fn("snippet-active?", snippet_active, Arity::Range(0, 1));
    m.register_fn("snippet-jump", snippet_jump);
    m.register_fn("snippet-stop", snippet_stop);
    m.register_native_fn("ui-open-cmd", ui_open_cmd, Arity::Range(1, 2));
    m.register_native_fn("ui-open", ui_open_exec, Arity::Range(1, 2));
    m.register_fn("ui-get-urls", ui_get_urls);
    m.register_native_fn("osc52-copy-sequence", osc52_copy_sequence, Arity::Exact(2));
    m.register_fn("osc52-parse-paste", osc52_parse_paste);
    m.register_fn("osc52-send", osc52_send);
    m.register_fn("osc52-da1-supports?", osc52_da1_supports);
    m.register_fn("osc52-xtgettcap-ms-supports?", osc52_xtgettcap_ms_supports);
    m.register_fn("editorconfig-resolve", editorconfig_resolve);
    m.register_native_fn("man-open-page", man_open_page, Arity::Range(0, 3));
    m.register_fn("man-read-page", man_read_page);
    m.register_fn("man-refresh-page", man_refresh_page);
    m.register_fn("man-init-pager", man_init_pager);
    m.register_fn("man-show-toc", man_show_toc);
    m.register_fn("man-register-autocmds", man_register_autocmds);
    m.register_native_fn(
        "comment-toggle-lines",
        comment_toggle_lines,
        Arity::Exact(2),
    );
    m.register_fn("version-parse", version_parse);
    m.register_fn("version-parse-strict", version_parse_strict);
    m.register_fn("version-lt", version_lt);
    m.register_fn("version-eq", version_eq);
    m.register_fn("version-gt", version_gt);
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
}
