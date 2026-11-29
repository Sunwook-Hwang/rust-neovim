//! EditorConfig runtime plugin (`plugin/editorconfig.lua` + `lua/editorconfig.lua`).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use super::{AutocmdSpec, HostValue, LogLevel, PluginHost};
use crate::script::Object;

pub(crate) const AUGROUP: &str = "nvim.editorconfig";

/// Built-in EditorConfig property names (exposed for `syntax/editorconfig.vim`).
const PROPERTY_NAMES: &[&str] = &[
    "charset",
    "end_of_line",
    "indent_size",
    "indent_style",
    "insert_final_newline",
    "max_line_length",
    "root",
    "spelling_language",
    "tab_width",
    "trim_trailing_whitespace",
];

/// Returns all built-in EditorConfig property names (used by `syntax/editorconfig.vim`).
pub(crate) fn property_names() -> &'static [&'static str] {
    PROPERTY_NAMES
}

/// Registers the `nvim.editorconfig` augroup and `BufNewFile`/`BufRead`/`BufFilePost` autocmd.
pub(crate) fn register<H: PluginHost>(host: &mut H) {
    host.create_augroup(AUGROUP, true);
    PluginHost::create_autocmd(
        host,
        AutocmdSpec {
            group: AUGROUP.to_string(),
            events: vec![
                "BufNewFile".to_string(),
                "BufRead".to_string(),
                "BufFilePost".to_string(),
            ],
            patterns: Vec::new(),
            buffer: None,
            nested: false,
            once: false,
            desc: None,
            callback_id: "editorconfig.config".to_string(),
        },
    );
}

// ---------------------------------------------------------------------------
// EditorConfig glob parser & matcher
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum ClassItem {
    Single(char),
    Range(char, char),
}

#[derive(Debug, Clone)]
enum GlobToken {
    Literal(char),
    AnyNonSlash,
    Star,
    DoubleStar,
    CharClass {
        negated: bool,
        items: Vec<ClassItem>,
    },
    Choice(Vec<Vec<GlobToken>>),
    NumRange {
        min: i64,
        max: i64,
    },
}

fn parse_glob_tokens(chars: &[char], idx: &mut usize, stop_at_brace: bool) -> Vec<GlobToken> {
    let mut tokens = Vec::new();
    while *idx < chars.len() {
        let ch = chars[*idx];
        if stop_at_brace && (ch == ',' || ch == '}') {
            break;
        }
        match ch {
            '\\' => {
                *idx += 1;
                if *idx < chars.len() {
                    tokens.push(GlobToken::Literal(chars[*idx]));
                    *idx += 1;
                } else {
                    tokens.push(GlobToken::Literal('\\'));
                }
            }
            '*' => {
                if *idx + 1 < chars.len() && chars[*idx + 1] == '*' {
                    while *idx < chars.len() && chars[*idx] == '*' {
                        *idx += 1;
                    }
                    tokens.push(GlobToken::DoubleStar);
                } else {
                    *idx += 1;
                    tokens.push(GlobToken::Star);
                }
            }
            '?' => {
                *idx += 1;
                tokens.push(GlobToken::AnyNonSlash);
            }
            '[' => {
                if let Some((tok, next_idx)) = parse_char_class(chars, *idx) {
                    tokens.push(tok);
                    *idx = next_idx;
                } else {
                    tokens.push(GlobToken::Literal('['));
                    *idx += 1;
                }
            }
            '{' => {
                if let Some((tok, next_idx)) = parse_brace(chars, *idx) {
                    tokens.push(tok);
                    *idx = next_idx;
                } else {
                    tokens.push(GlobToken::Literal('{'));
                    *idx += 1;
                }
            }
            _ => {
                tokens.push(GlobToken::Literal(ch));
                *idx += 1;
            }
        }
    }
    tokens
}

fn parse_char_class(chars: &[char], start: usize) -> Option<(GlobToken, usize)> {
    let mut i = start + 1;
    if i >= chars.len() {
        return None;
    }
    let negated = if chars[i] == '!' || chars[i] == '^' {
        i += 1;
        true
    } else {
        false
    };
    let mut items = Vec::new();
    let content_start = i;
    while i < chars.len() {
        if chars[i] == ']' && i > content_start {
            return Some((GlobToken::CharClass { negated, items }, i + 1));
        }
        let c = if chars[i] == '\\' && i + 1 < chars.len() {
            i += 1;
            chars[i]
        } else {
            chars[i]
        };
        if i + 2 < chars.len() && chars[i + 1] == '-' && chars[i + 2] != ']' {
            let end_c = if chars[i + 2] == '\\' && i + 3 < chars.len() {
                i += 1;
                chars[i + 2]
            } else {
                chars[i + 2]
            };
            items.push(ClassItem::Range(c, end_c));
            i += 3;
        } else {
            items.push(ClassItem::Single(c));
            i += 1;
        }
    }
    None
}

fn parse_num_range(inner: &str) -> Option<(i64, i64)> {
    let (left, right) = inner.split_once("..")?;
    if left.is_empty() || right.is_empty() || right.contains("..") {
        return None;
    }
    let a = left.parse::<i64>().ok()?;
    let b = right.parse::<i64>().ok()?;
    Some((a.min(b), a.max(b)))
}

fn parse_brace(chars: &[char], start: usize) -> Option<(GlobToken, usize)> {
    // First check for simple numeric range `{num1..num2}` without nested braces/commas.
    if let Some(close_rel) = chars[start + 1..].iter().position(|&c| c == '}') {
        let close = start + 1 + close_rel;
        let inner: String = chars[start + 1..close].iter().collect();
        if !inner.contains('{')
            && !inner.contains(',')
            && let Some((min, max)) = parse_num_range(&inner)
        {
            return Some((GlobToken::NumRange { min, max }, close + 1));
        }
    }

    let mut i = start + 1;
    let mut alternatives = Vec::new();
    let mut saw_comma = false;
    loop {
        let branch = parse_glob_tokens(chars, &mut i, true);
        alternatives.push(branch);
        if i >= chars.len() {
            return None;
        }
        if chars[i] == ',' {
            saw_comma = true;
            i += 1;
        } else if chars[i] == '}' {
            i += 1;
            break;
        } else {
            return None;
        }
    }
    if !saw_comma {
        return None;
    }
    Some((GlobToken::Choice(alternatives), i))
}

fn match_tokens(tokens: &[GlobToken], input: &[char]) -> bool {
    if tokens.is_empty() {
        return input.is_empty();
    }
    match &tokens[0] {
        GlobToken::Literal(expected) => {
            input.first() == Some(expected) && match_tokens(&tokens[1..], &input[1..])
        }
        GlobToken::AnyNonSlash => {
            input.first().is_some_and(|&c| c != '/') && match_tokens(&tokens[1..], &input[1..])
        }
        GlobToken::Star => {
            // `*` matches 0 or more non-`/` characters.
            let mut n = 0;
            loop {
                if match_tokens(&tokens[1..], &input[n..]) {
                    return true;
                }
                if n >= input.len() || input[n] == '/' {
                    return false;
                }
                n += 1;
            }
        }
        GlobToken::DoubleStar => {
            for n in 0..=input.len() {
                if match_tokens(&tokens[1..], &input[n..]) {
                    return true;
                }
            }
            false
        }
        GlobToken::CharClass { negated, items } => {
            let Some(&c) = input.first() else {
                return false;
            };
            if c == '/' {
                return false;
            }
            let matched = items.iter().any(|item| match *item {
                ClassItem::Single(s) => c == s,
                ClassItem::Range(lo, hi) => c >= lo && c <= hi,
            });
            let ok = if *negated { !matched } else { matched };
            ok && match_tokens(&tokens[1..], &input[1..])
        }
        GlobToken::Choice(alternatives) => {
            for alt in alternatives {
                let mut combined = Vec::with_capacity(alt.len() + tokens.len() - 1);
                combined.extend_from_slice(alt);
                combined.extend_from_slice(&tokens[1..]);
                if match_tokens(&combined, input) {
                    return true;
                }
            }
            false
        }
        GlobToken::NumRange { min, max } => {
            if input.is_empty() {
                return false;
            }
            let start = usize::from(input[0] == '-');
            let mut end = start;
            while end < input.len() && input[end].is_ascii_digit() {
                end += 1;
                let s: String = input[..end].iter().collect();
                if let Ok(val) = s.parse::<i64>()
                    && val >= *min
                    && val <= *max
                    && match_tokens(&tokens[1..], &input[end..])
                {
                    return true;
                }
            }
            false
        }
    }
}

/// Matches an EditorConfig glob pattern against a path string.
pub(crate) fn glob_match(pattern: &str, path: &str) -> bool {
    let pat_chars: Vec<char> = pattern.chars().collect();
    let mut idx = 0;
    let tokens = parse_glob_tokens(&pat_chars, &mut idx, false);
    let path_chars: Vec<char> = path.chars().collect();
    match_tokens(&tokens, &path_chars)
}

/// Resolves an `.editorconfig` section header glob relative to `dir`.
pub(crate) fn resolve_section_glob(dir: &str, section_glob: &str) -> String {
    if section_glob.contains('/') {
        let base = dir.trim_end_matches('/');
        let rel = section_glob.trim_start_matches('/');
        format!("{base}/{rel}")
    } else {
        format!("**/{section_glob}")
    }
}

// ---------------------------------------------------------------------------
// INI parsing & directory traversal
// ---------------------------------------------------------------------------

/// Result of parsing a single `.editorconfig` file for a target filepath.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct ParsedFile {
    pub root: bool,
    pub properties: BTreeMap<String, String>,
}

enum ParsedLine {
    Section(String),
    KeyValue(String, String),
    Ignore,
}

fn parse_line(line: &str) -> ParsedLine {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
        return ParsedLine::Ignore;
    }
    if trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.len() >= 2 {
        return ParsedLine::Section(trimmed[1..trimmed.len() - 1].to_string());
    }
    if let Some(sep) = trimmed.find(['=', ':']) {
        let key = trimmed[..sep].trim();
        let val = trimmed[sep + 1..].trim();
        if !key.is_empty() && !key.contains(' ') {
            return ParsedLine::KeyValue(key.to_ascii_lowercase(), val.to_ascii_lowercase());
        }
    }
    ParsedLine::Ignore
}

/// Parses the contents of an `.editorconfig` file located in `dir` for `filepath`.
pub(crate) fn parse_content(filepath: &str, dir: &str, content: &str) -> ParsedFile {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut out = ParsedFile::default();
    let mut current_matches = false;

    for line in content.lines() {
        match parse_line(line) {
            ParsedLine::Ignore => {}
            ParsedLine::Section(glob) => {
                let full_glob = resolve_section_glob(dir, &glob);
                current_matches = glob_match(&full_glob, filepath);
            }
            ParsedLine::KeyValue(key, val) => {
                if key == "root" {
                    if val == "true" {
                        out.root = true;
                    } else if val == "false" {
                        out.root = false;
                    }
                } else if current_matches {
                    out.properties.insert(key, val);
                }
            }
        }
    }

    out
}

/// Walks parent directories of `filepath`, collecting `.editorconfig` properties
/// and optional `root` boolean until `root = true` or the filesystem root is reached.
pub(crate) fn resolve_for_path_with_root(
    filepath: &Path,
) -> (BTreeMap<String, String>, Option<bool>) {
    let filepath_str = filepath.to_string_lossy().replace('\\', "/");
    let mut opts = BTreeMap::new();
    let mut root_val = None;

    for parent in filepath.ancestors().skip(1) {
        let ec_path = parent.join(".editorconfig");
        if let Ok(content) = fs::read_to_string(&ec_path) {
            let dir_str = parent.to_string_lossy().replace('\\', "/");
            let parsed = parse_content(&filepath_str, &dir_str, &content);
            for (k, v) in parsed.properties {
                opts.entry(k).or_insert(v);
            }
            if parsed.root {
                root_val.get_or_insert(true);
                break;
            }
        }
    }

    (opts, root_val)
}

/// Walks parent directories of `filepath`, collecting `.editorconfig` properties
/// until `root = true` or the filesystem root is reached.
pub(crate) fn resolve_for_path(filepath: &Path) -> BTreeMap<String, String> {
    resolve_for_path_with_root(filepath).0
}

// ---------------------------------------------------------------------------
// Property application
// ---------------------------------------------------------------------------

/// The editor operations property application needs (a subset of [`PluginHost`]).
pub(crate) trait EditorconfigHost {
    fn buf_option(&self, buf: i64, name: &str) -> Option<HostValue>;
    fn set_buf_option_value(&mut self, buf: i64, name: &str, value: HostValue);
    fn add_autocmd(&mut self, spec: AutocmdSpec) -> u32;
    fn remove_autocmds(&mut self, group: &str, event: Option<&str>, buffer: Option<i64>);
    fn warn(&mut self, level: LogLevel, msg: &str);
}

impl<T: PluginHost> EditorconfigHost for T {
    fn buf_option(&self, buf: i64, name: &str) -> Option<HostValue> {
        PluginHost::get_buf_option(self, buf, name)
    }
    fn set_buf_option_value(&mut self, buf: i64, name: &str, value: HostValue) {
        PluginHost::set_buf_option(self, buf, name, value);
    }
    fn add_autocmd(&mut self, spec: AutocmdSpec) -> u32 {
        PluginHost::create_autocmd(self, spec)
    }
    fn remove_autocmds(&mut self, group: &str, event: Option<&str>, buffer: Option<i64>) {
        PluginHost::clear_autocmds(self, group, event, buffer);
    }
    fn warn(&mut self, level: LogLevel, msg: &str) {
        PluginHost::notify(self, level, msg);
    }
}

#[cold]
#[inline(never)]
fn apply_single_property<H: EditorconfigHost>(
    host: &mut H,
    buf: i64,
    key: &str,
    val: &str,
    all_props: &BTreeMap<String, String>,
) -> Result<(), String> {
    match key {
        "root" => Ok(()),
        "charset" => match val {
            "utf-8" | "utf-8-bom" => {
                host.set_buf_option_value(buf, "fileencoding", HostValue::Str("utf-8".to_string()));
                host.set_buf_option_value(buf, "bomb", HostValue::Bool(val == "utf-8-bom"));
                Ok(())
            }
            "utf-16be" => {
                host.set_buf_option_value(buf, "fileencoding", HostValue::Str("utf-16".to_string()));
                Ok(())
            }
            "latin1" | "utf-16le" => {
                host.set_buf_option_value(buf, "fileencoding", HostValue::Str(val.to_string()));
                Ok(())
            }
            _ => Err(
                "charset must be one of \"utf-8\", \"utf-8-bom\", \"latin1\", \"utf-16be\", or \"utf-16le\""
                    .to_string(),
            ),
        },
        "end_of_line" => {
            let ff = match val {
                "lf" => "unix",
                "crlf" => "dos",
                "cr" => "mac",
                _ => return Err("end_of_line must be one of \"lf\", \"crlf\", or \"cr\"".to_string()),
            };
            host.set_buf_option_value(buf, "fileformat", HostValue::Str(ff.to_string()));
            Ok(())
        }
        "indent_style" => match val {
            "tab" | "space" => {
                host.set_buf_option_value(buf, "expandtab", HostValue::Bool(val == "space"));
                if val == "tab" && !all_props.contains_key("indent_size") {
                    host.set_buf_option_value(buf, "shiftwidth", HostValue::Int(0));
                    host.set_buf_option_value(buf, "softtabstop", HostValue::Int(0));
                }
                Ok(())
            }
            _ => Err("indent_style must be either \"tab\" or \"space\"".to_string()),
        },
        "indent_size" => {
            if val == "tab" {
                host.set_buf_option_value(buf, "shiftwidth", HostValue::Int(0));
                host.set_buf_option_value(buf, "softtabstop", HostValue::Int(0));
            } else {
                let n = val
                    .parse::<i64>()
                    .map_err(|_| "indent_size must be an integer".to_string())?;
                host.set_buf_option_value(buf, "shiftwidth", HostValue::Int(n));
                host.set_buf_option_value(buf, "softtabstop", HostValue::Int(-1));
                if !all_props.contains_key("tab_width") {
                    host.set_buf_option_value(buf, "tabstop", HostValue::Int(n));
                }
            }
            Ok(())
        }
        "tab_width" => {
            let n = val
                .parse::<i64>()
                .map_err(|_| "tab_width must be an integer".to_string())?;
            host.set_buf_option_value(buf, "tabstop", HostValue::Int(n));
            Ok(())
        }
        "max_line_length" => {
            if val == "off" {
                host.set_buf_option_value(buf, "textwidth", HostValue::Int(0));
                Ok(())
            } else if let Ok(n) = val.parse::<i64>() {
                host.set_buf_option_value(buf, "textwidth", HostValue::Int(n));
                Ok(())
            } else {
                Err("max_line_length must be an integer or \"off\"".to_string())
            }
        }
        "trim_trailing_whitespace" => match val {
            "true" => {
                host.add_autocmd(AutocmdSpec {
                    group: AUGROUP.to_string(),
                    events: vec!["BufWritePre".to_string()],
                    patterns: Vec::new(),
                    buffer: Some(buf),
                    nested: false,
                    once: false,
                    desc: None,
                    callback_id: "editorconfig.trim_trailing_whitespace".to_string(),
                });
                Ok(())
            }
            "false" => {
                host.remove_autocmds(AUGROUP, Some("BufWritePre"), Some(buf));
                Ok(())
            }
            _ => Err("trim_trailing_whitespace must be either \"true\" or \"false\"".to_string()),
        },
        "insert_final_newline" => match val {
            "true" | "false" => {
                let enabled = val == "true";
                host.set_buf_option_value(buf, "fixendofline", HostValue::Bool(enabled));
                let current_eol = host
                    .buf_option(buf, "endofline")
                    .and_then(|v| v.as_bool());
                if current_eol != Some(enabled) {
                    host.add_autocmd(AutocmdSpec {
                        group: AUGROUP.to_string(),
                        events: vec!["BufWritePre".to_string()],
                        patterns: Vec::new(),
                        buffer: Some(buf),
                        nested: false,
                        once: true,
                        desc: None,
                        callback_id: format!("editorconfig.set_endofline.{enabled}"),
                    });
                }
                Ok(())
            }
            _ => Err("insert_final_newline must be either \"true\" or \"false\"".to_string()),
        },
        "spelling_language" => {
            let err_msg = "spelling_language must be of the format ss or ss-TT, where ss is an ISO 639 language code and TT is an ISO 3166 territory identifier.";
            let bytes = val.as_bytes();
            if bytes.len() == 2 && bytes.iter().all(u8::is_ascii_alphabetic) {
                host.set_buf_option_value(
                    buf,
                    "spelllang",
                    HostValue::Str(val.to_ascii_lowercase()),
                );
                Ok(())
            } else if bytes.len() == 5
                && bytes[0].is_ascii_alphabetic()
                && bytes[1].is_ascii_alphabetic()
                && bytes[2] == b'-'
                && bytes[3].is_ascii_alphabetic()
                && bytes[4].is_ascii_alphabetic()
            {
                let lang = format!(
                    "{}_{}",
                    val[0..2].to_ascii_lowercase(),
                    val[3..5].to_ascii_lowercase()
                );
                host.set_buf_option_value(buf, "spelllang", HostValue::Str(lang));
                Ok(())
            } else {
                Err(err_msg.to_string())
            }
        }
        _ => Ok(()),
    }
}

/// Applies resolved EditorConfig properties to `buf` via `host`, skipping `"unset"`
/// values and emitting warnings for invalid property values. Returns the map of
/// successfully applied properties.
#[cold]
#[inline(never)]
pub(crate) fn apply_properties<H: EditorconfigHost>(
    host: &mut H,
    buf: i64,
    props: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut applied = BTreeMap::new();
    for (key, val) in props {
        if val == "unset" || !PROPERTY_NAMES.contains(&key.as_str()) {
            continue;
        }
        match apply_single_property(host, buf, key, val, props) {
            Ok(()) => {
                applied.insert(key.clone(), val.clone());
            }
            Err(err) => {
                host.warn(
                    LogLevel::Warn,
                    &format!("editorconfig: invalid value for option {key}: {val}. {err}"),
                );
            }
        }
    }
    applied
}

// ---------------------------------------------------------------------------
// Live editor: `plugin/editorconfig.lua` without a script engine
// ---------------------------------------------------------------------------

#[cold]
#[inline(never)]
fn api(name: &str, args: Vec<Object>) -> Result<Object, String> {
    crate::runtime_rs::lsp::api::call(name, &args)
}

#[cold]
#[inline(never)]
fn buf_scope(buf: i64) -> Object {
    Object::Dict(vec![("buf".to_owned(), Object::Int(buf))])
}

/// [`EditorconfigHost`] backed by the editor API.
struct ApiHost;

impl EditorconfigHost for ApiHost {
    #[cold]
    #[inline(never)]
    fn buf_option(&self, buf: i64, name: &str) -> Option<HostValue> {
        match api(
            "nvim_get_option_value",
            vec![Object::Str(name.to_owned()), buf_scope(buf)],
        ) {
            Ok(Object::Bool(b)) => Some(HostValue::Bool(b)),
            Ok(Object::Int(n)) => Some(HostValue::Int(n)),
            Ok(Object::Str(s)) => Some(HostValue::Str(s)),
            _ => None,
        }
    }

    #[cold]
    #[inline(never)]
    fn set_buf_option_value(&mut self, buf: i64, name: &str, value: HostValue) {
        let value = match value {
            HostValue::Bool(b) => Object::Bool(b),
            HostValue::Int(n) => Object::Int(n),
            HostValue::Str(s) => Object::Str(s),
            HostValue::Null => Object::Nil,
        };
        let _ = api(
            "nvim_set_option_value",
            vec![Object::Str(name.to_owned()), value, buf_scope(buf)],
        );
    }

    #[cold]
    #[inline(never)]
    fn add_autocmd(&mut self, spec: AutocmdSpec) -> u32 {
        use crate::api::autocmd::{AutocmdOptions, create_autocmd};
        use crate::script::{NativeEvent, NativeResult, ScriptFn, native};

        let cb = match spec.callback_id.as_str() {
            "editorconfig.trim_trailing_whitespace" => native::register(|_| {
                let view = api(
                    "nvim_call_function",
                    vec![
                        Object::Str("winsaveview".to_owned()),
                        Object::Array(Vec::new()),
                    ],
                );
                let _ = api(
                    "nvim_command",
                    vec![Object::Str("silent! undojoin".to_owned())],
                );
                let _ = api(
                    "nvim_command",
                    vec![Object::Str(
                        r"silent keepjumps keeppatterns %s/\s\+$//e".to_owned(),
                    )],
                );
                if let Ok(view) = view {
                    let _ = api(
                        "nvim_call_function",
                        vec![
                            Object::Str("winrestview".to_owned()),
                            Object::Array(vec![view]),
                        ],
                    );
                }
                NativeResult::Keep
            }),
            id => {
                let Some(enabled) = id.strip_prefix("editorconfig.set_endofline.") else {
                    return 0;
                };
                let enabled = enabled == "true";
                native::register(move |event| {
                    if let NativeEvent::Autocmd(ev) = event {
                        let _ = api(
                            "nvim_set_option_value",
                            vec![
                                Object::Str("endofline".to_owned()),
                                Object::Bool(enabled),
                                buf_scope(i64::from(ev.buf)),
                            ],
                        );
                    }
                    NativeResult::Keep
                })
            }
        };
        let events: Vec<&str> = spec.events.iter().map(String::as_str).collect();
        let opts = AutocmdOptions {
            group: Some(Object::Str(spec.group.clone())),
            buffer: spec.buffer.and_then(|b| i32::try_from(b).ok()),
            once: spec.once,
            nested: spec.nested,
            ..Default::default()
        };
        create_autocmd(&events, opts, ScriptFn::native(cb))
            .map_or(0, |id| u32::try_from(id).unwrap_or(0))
    }

    #[cold]
    #[inline(never)]
    fn remove_autocmds(&mut self, group: &str, event: Option<&str>, buffer: Option<i64>) {
        let mut opts = vec![("group".to_owned(), Object::Str(group.to_owned()))];
        if let Some(event) = event {
            opts.push(("event".to_owned(), Object::Str(event.to_owned())));
        }
        if let Some(buf) = buffer {
            opts.push(("buffer".to_owned(), Object::Int(buf)));
        }
        let _ = api("nvim_clear_autocmds", vec![Object::Dict(opts)]);
    }

    /// `vim.notify_once(msg, vim.log.levels.WARN)`.
    #[cold]
    #[inline(never)]
    fn warn(&mut self, _level: LogLevel, msg: &str) {
        thread_local! {
            static SHOWN: core::cell::RefCell<std::collections::HashSet<String>> = Default::default();
        }
        if SHOWN.with(|shown| shown.borrow_mut().insert(msg.to_owned())) {
            let chunk = Object::Array(vec![
                Object::Str(msg.to_owned()),
                Object::Str("WarningMsg".to_owned()),
            ]);
            let _ = api(
                "nvim_echo",
                vec![
                    Object::Array(vec![chunk]),
                    Object::Bool(true),
                    Object::Dict(Vec::new()),
                ],
            );
        }
    }
}

/// `vim.F.if_nil(vim.b.editorconfig, vim.g.editorconfig, true)`: only `v:false` turns it off.
#[cold]
#[inline(never)]
fn enabled_for(buf: i64) -> bool {
    let value = api(
        "nvim_buf_get_var",
        vec![Object::Int(buf), Object::Str("editorconfig".to_owned())],
    )
    .or_else(|_| api("nvim_get_var", vec![Object::Str("editorconfig".to_owned())]));
    !matches!(value, Ok(Object::Bool(false)))
}

/// `require('editorconfig').config(buf)`.
#[cold]
#[inline(never)]
fn config(buf: i64) {
    if api("nvim_buf_is_valid", vec![Object::Int(buf)]) != Ok(Object::Bool(true)) {
        return;
    }
    let mut host = ApiHost;
    let Ok(Object::Str(path)) = api("nvim_buf_get_name", vec![Object::Int(buf)]) else {
        return;
    };
    if path.is_empty()
        || EditorconfigHost::buf_option(&host, buf, "buftype")
            != Some(HostValue::Str(String::new()))
        || EditorconfigHost::buf_option(&host, buf, "modifiable") != Some(HostValue::Bool(true))
    {
        return;
    }
    let (props, root) = resolve_for_path_with_root(Path::new(&path));
    let mut applied: Vec<(String, Object)> = apply_properties(&mut host, buf, &props)
        .into_iter()
        .map(|(k, v)| (k, Object::Str(v)))
        .collect();
    if let Some(root) = root {
        applied.push(("root".to_owned(), Object::Bool(root)));
    }
    let _ = api(
        "nvim_buf_set_var",
        vec![
            Object::Int(buf),
            Object::Str("editorconfig".to_owned()),
            Object::Dict(applied),
        ],
    );
}

/// `plugin/editorconfig.lua` with a native callback, so opening a file under `.editorconfig`
/// applies it without booting Steel (`--clean`, `-u NONE`, no `init.scm`).
#[cold]
#[inline(never)]
pub(crate) fn register_native() {
    use crate::api::autocmd::{AutocmdOptions, create_autocmd};
    use crate::script::{NativeEvent, NativeResult, ScriptFn, native};

    let Ok(group) = api(
        "nvim_create_augroup",
        vec![
            Object::Str(AUGROUP.to_owned()),
            Object::Dict(vec![("clear".to_owned(), Object::Bool(true))]),
        ],
    ) else {
        return;
    };
    let cb = native::register(|event| {
        if let NativeEvent::Autocmd(ev) = event
            && enabled_for(i64::from(ev.buf))
        {
            config(i64::from(ev.buf));
        }
        NativeResult::Keep
    });
    let _ = create_autocmd(
        &["BufNewFile", "BufRead", "BufFilePost"],
        AutocmdOptions {
            group: Some(group),
            ..Default::default()
        },
        ScriptFn::native(cb),
    );
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::super::test_support::MockPluginEnv;
    use super::*;

    fn unique_temp_dir(label: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock after epoch")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "reovim-editorconfig-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn glob_matcher_covers_editorconfig_syntax() {
        // `*` does not match `/`
        assert!(glob_match("/repo/*.rs", "/repo/main.rs"));
        assert!(!glob_match("/repo/*.rs", "/repo/src/main.rs"));
        // `**` matches across `/`
        assert!(glob_match("/repo/**/*.rs", "/repo/src/deep/main.rs"));
        // `?` matches single non-slash
        assert!(glob_match("file?.txt", "file1.txt"));
        assert!(!glob_match("file?.txt", "file/.txt"));
        // Character classes and negation
        assert!(glob_match("file[0-9].txt", "file7.txt"));
        assert!(!glob_match("file[!0-9].txt", "file7.txt"));
        assert!(glob_match("file[!0-9].txt", "filea.txt"));
        // Brace alternatives
        assert!(glob_match("**/*.{rs,toml,md}", "/a/b/Cargo.toml"));
        assert!(!glob_match("**/*.{rs,toml,md}", "/a/b/main.c"));
        // Numeric ranges
        assert!(glob_match("part{1..12}.txt", "part10.txt"));
        assert!(!glob_match("part{1..12}.txt", "part13.txt"));
        // Leading `/` anchoring
        assert_eq!(resolve_section_glob("/repo", "/Makefile"), "/repo/Makefile");
        assert_eq!(resolve_section_glob("/repo", "*.rs"), "**/*.rs");
    }

    #[test]
    fn directory_walk_respects_root_true_and_child_precedence() {
        let root = unique_temp_dir("walk");
        let outer = root.join("outer");
        let project = outer.join("project");
        let sub = project.join("src");
        fs::create_dir_all(&sub).expect("create nested dirs");

        fs::write(
            outer.join(".editorconfig"),
            "[*]\nindent_size = 8\nmax_line_length = 120\n",
        )
        .expect("write outer");
        fs::write(
            project.join(".editorconfig"),
            "root = true\n\n[*]\nindent_style = space\nindent_size = 4\n",
        )
        .expect("write project");
        fs::write(
            sub.join(".editorconfig"),
            "[*.rs]\nindent_size = 2\ntrim_trailing_whitespace = true\n",
        )
        .expect("write sub");

        let resolved = resolve_for_path(&sub.join("lib.rs"));
        assert_eq!(
            resolved.get("indent_style").map(String::as_str),
            Some("space")
        );
        assert_eq!(resolved.get("indent_size").map(String::as_str), Some("2"));
        assert_eq!(
            resolved.get("trim_trailing_whitespace").map(String::as_str),
            Some("true")
        );
        // `root = true` in project/.editorconfig stops walk before outer/.editorconfig
        assert!(!resolved.contains_key("max_line_length"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn apply_all_nine_properties_and_unset() {
        let mut host = MockPluginEnv::default();
        host.set_buf_option(1, "endofline", HostValue::Bool(false));

        let mut props = BTreeMap::new();
        props.insert("charset".to_string(), "utf-8-bom".to_string());
        props.insert("end_of_line".to_string(), "crlf".to_string());
        props.insert("indent_style".to_string(), "space".to_string());
        props.insert("indent_size".to_string(), "4".to_string());
        props.insert("tab_width".to_string(), "8".to_string());
        props.insert("max_line_length".to_string(), "100".to_string());
        props.insert("trim_trailing_whitespace".to_string(), "true".to_string());
        props.insert("insert_final_newline".to_string(), "true".to_string());
        props.insert("spelling_language".to_string(), "en-US".to_string());

        let applied = apply_properties(&mut host, 1, &props);
        assert_eq!(applied.len(), 9);
        assert_eq!(
            host.get_buf_option(1, "fileencoding"),
            Some(HostValue::Str("utf-8".to_string()))
        );
        assert_eq!(host.get_buf_option(1, "bomb"), Some(HostValue::Bool(true)));
        assert_eq!(
            host.get_buf_option(1, "fileformat"),
            Some(HostValue::Str("dos".to_string()))
        );
        assert_eq!(
            host.get_buf_option(1, "expandtab"),
            Some(HostValue::Bool(true))
        );
        assert_eq!(
            host.get_buf_option(1, "shiftwidth"),
            Some(HostValue::Int(4))
        );
        assert_eq!(
            host.get_buf_option(1, "softtabstop"),
            Some(HostValue::Int(-1))
        );
        assert_eq!(host.get_buf_option(1, "tabstop"), Some(HostValue::Int(8)));
        assert_eq!(
            host.get_buf_option(1, "textwidth"),
            Some(HostValue::Int(100))
        );
        assert_eq!(
            host.get_buf_option(1, "fixendofline"),
            Some(HostValue::Bool(true))
        );
        assert_eq!(
            host.get_buf_option(1, "spelllang"),
            Some(HostValue::Str("en_us".to_string()))
        );
        assert_eq!(host.autocmds.len(), 2);

        // `unset` is skipped without modifying options or emitting warnings
        let mut unset_props = BTreeMap::new();
        unset_props.insert("max_line_length".to_string(), "unset".to_string());
        let unset_applied = apply_properties(&mut host, 1, &unset_props);
        assert!(unset_applied.is_empty());
        assert!(host.notifications.is_empty());
        assert!(property_names().contains(&"spelling_language"));
    }
}
