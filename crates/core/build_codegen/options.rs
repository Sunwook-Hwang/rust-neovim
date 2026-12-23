//! Pure-Rust replacement for Neovim's `gen_options.lua`.
//!
//! Parses `spec/options.lua` directly, resolves platform
//! conditionals and native C header macros (`option_vars.h`, `globals.h`,
//! `ascii_defs.h`, `buffer_defs.h`, `option_defs.h`), and renders
//! `OUT_DIR/options_table.rs` without requiring `options.generated.h` or
//! `options_enum.generated.h`.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    env,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

use super::lua_value::{LuaParser, LuaTable, LuaValue};

/// `#if` state: `Some(active)` for conditions the target decides, `None` when the condition
/// is not one of the platform macros below (definitions under it must not be used).
pub type Cond = Option<bool>;

fn cond_and(a: Cond, b: Cond) -> Cond {
    match (a, b) {
        (Some(false), _) | (_, Some(false)) => Some(false),
        (Some(true), Some(true)) => Some(true),
        _ => None,
    }
}

/// Target platform configuration for resolving `#if defined(...)` branches.
#[derive(Debug, Clone, Copy)]
pub struct TargetPlatform {
    pub windows: bool,
    pub unix: bool,
    pub macos: bool,
    pub linux: bool,
}

impl TargetPlatform {
    /// Reads target platform from Cargo's `CARGO_CFG_TARGET_*` env vars (in `build.rs`),
    /// falling back to `cfg!(...)` when invoked outside `build.rs` (e.g. unit tests).
    pub fn from_env_or_host() -> Self {
        if let Ok(os) = env::var("CARGO_CFG_TARGET_OS") {
            let unix = env::var("CARGO_CFG_TARGET_FAMILY")
                .is_ok_and(|f| f.split(',').any(|f| f == "unix"));
            Self {
                windows: os == "windows",
                unix,
                macos: os == "macos",
                linux: os == "linux",
            }
        } else {
            Self {
                windows: cfg!(target_os = "windows"),
                unix: cfg!(unix),
                macos: cfg!(target_os = "macos"),
                linux: cfg!(target_os = "linux"),
            }
        }
    }

    pub fn eval(&self, name: &str) -> Cond {
        Some(match name {
            "MSWIN" | "BACKSLASH_IN_FILENAME" | "USE_CRNL" => self.windows,
            "UNIX" => self.unix,
            "__APPLE__" => self.macos,
            "__linux__" => self.linux,
            "CASE_INSENSITIVE_FILENAME" => self.windows || self.macos,
            _ => return None,
        })
    }
}

/// Preprocessor conditional stack: `(parent, taken, current)` per open `#if`.
#[derive(Default)]
pub struct Conditionals(Vec<(Cond, Cond, Cond)>);

impl Conditionals {
    pub fn active(&self) -> Cond {
        self.0.last().map_or(Some(true), |frame| frame.2)
    }

    /// Applies a directive line; returns false for lines that are not conditionals.
    pub fn directive(&mut self, line: &str, defined: impl Fn(&str) -> Cond) -> bool {
        let line = line.trim_start_matches('#').trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        let test = |rest: &str| -> Cond {
            if let Some(name) = rest
                .strip_prefix("defined(")
                .and_then(|r| r.strip_suffix(')'))
            {
                defined(name)
            } else if let Some(name) = rest
                .strip_prefix("!defined(")
                .and_then(|r| r.strip_suffix(')'))
            {
                defined(name).map(|d| !d)
            } else {
                None
            }
        };
        match word {
            "if" | "ifdef" | "ifndef" => {
                let value = match word {
                    "ifdef" => defined(rest),
                    "ifndef" => defined(rest).map(|d| !d),
                    _ => test(rest),
                };
                let parent = self.active();
                self.0.push((parent, value, cond_and(parent, value)));
            }
            "elif" => {
                let (parent, taken, _) = self.0.pop().expect("#elif without #if");
                let value = test(rest);
                let current = cond_and(parent, cond_and(taken.map(|t| !t), value));
                let taken = match (taken, value) {
                    (Some(true), _) | (_, Some(true)) => Some(true),
                    (Some(false), Some(false)) => Some(false),
                    _ => None,
                };
                self.0.push((parent, taken, current));
            }
            "else" => {
                let (parent, taken, _) = self.0.pop().expect("#else without #if");
                self.0
                    .push((parent, Some(true), cond_and(parent, taken.map(|t| !t))));
            }
            "endif" => {
                self.0.pop().expect("#endif without #if");
            }
            _ => return false,
        }
        true
    }
}

/// Drops a trailing `//` comment outside string and character literals.
pub fn strip_comment(text: &str) -> &str {
    let bytes = text.as_bytes();
    let (mut i, mut quote) = (0, None);
    while i < bytes.len() {
        match (quote, bytes[i]) {
            (Some(_), b'\\') => i += 1,
            (Some(q), c) if c == q => quote = None,
            (None, c @ (b'"' | b'\'')) => quote = Some(c),
            (None, b'/') if bytes.get(i + 1) == Some(&b'/') => return &text[..i],
            _ => {}
        }
        i += 1;
    }
    text
}

/// Object-like `#define`s of the Native headers (continuations joined); `None` marks a
/// definition under a condition the target does not decide.
pub fn native_macros(headers: &[PathBuf], plat: TargetPlatform) -> HashMap<String, Option<String>> {
    let mut macros = HashMap::new();
    for path in headers {
        let text = fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("read Native header {}: {e}", path.display()))
            .replace("\\\n", " ");
        let mut conditionals = Conditionals::default();
        for line in text.lines().map(str::trim) {
            if !line.starts_with('#') {
                continue;
            }
            let known = |name: &str| plat.eval(name).or(Some(macros.contains_key(name)));
            if conditionals.directive(line, known) {
                continue;
            }
            let Some(rest) = line.trim_start_matches('#').trim().strip_prefix("define ") else {
                continue;
            };
            let rest = rest.trim_start();
            let end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            let (name, value) = rest.split_at(end);
            if value.starts_with('(') || conditionals.active() == Some(false) {
                continue;
            }
            let value = (conditionals.active() == Some(true))
                .then(|| strip_comment(value).trim().to_owned());
            macros.entry(name.to_owned()).or_insert(value);
        }
    }
    macros
}

/// Decodes the C string literal at the start of `text`; returns its bytes and the rest.
pub fn c_literal(text: &str) -> (Vec<u8>, &str) {
    let (quote, body) = text.split_at(1);
    let quote = quote.as_bytes()[0];
    assert!(quote == b'"' || quote == b'\'', "C literal: {text}");
    let bytes = body.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while bytes[i] != quote {
        if bytes[i] != b'\\' {
            out.push(bytes[i]);
            i += 1;
            continue;
        }
        i += 1;
        let c = bytes[i];
        i += 1;
        out.push(match c {
            b'n' => b'\n',
            b't' => b'\t',
            b'r' => b'\r',
            b'\\' | b'"' | b'\'' | b'?' => c,
            b'0'..=b'7' => {
                let mut value = u32::from(c - b'0');
                for _ in 0..2 {
                    match bytes.get(i) {
                        Some(d @ b'0'..=b'7') => {
                            value = value * 8 + u32::from(d - b'0');
                            i += 1;
                        }
                        _ => break,
                    }
                }
                u8::try_from(value).expect("octal escape")
            }
            b'x' => {
                let end = i + body[i..]
                    .find(|c: char| !c.is_ascii_hexdigit())
                    .expect("hex escape");
                let value = u8::from_str_radix(&body[i..end], 16).expect("hex escape");
                i = end;
                value
            }
            _ => panic!("unsupported C escape \\{}", c as char),
        });
    }
    (out, &body[i + 1..])
}

/// Option-table evaluation context: enum constants and the Native object-like macros.
pub struct OptionNames {
    pub constants: HashMap<String, i64>,
    pub macros: HashMap<String, Option<String>>,
}

impl OptionNames {
    pub fn load_native(native_dir: &Path, plat: TargetPlatform) -> (Self, Vec<PathBuf>) {
        let headers: Vec<PathBuf> = [
            "option_vars.h",
            "globals.h",
            "ascii_defs.h",
            "buffer_defs.h",
        ]
        .iter()
        .map(|name| native_dir.join(name))
        .collect();
        let mut names = Self {
            constants: HashMap::new(),
            macros: native_macros(&headers, plat),
        };
        let defs_path = native_dir.join("option_defs.h");
        let defs = fs::read_to_string(&defs_path)
            .unwrap_or_else(|e| panic!("read {}: {e}", defs_path.display()));
        for name in ["OptFlags", "OptValType", "OptScope"] {
            names.enumeration(&defs, name);
        }
        let mut watched = headers;
        watched.push(defs_path);
        (names, watched)
    }

    fn macro_text(&self, name: &str) -> &str {
        match self.macros.get(name) {
            Some(Some(value)) => value,
            Some(None) => panic!("macro {name} is defined under an undecided condition"),
            None => panic!("unknown macro {name}"),
        }
    }

    /// A string expression: adjacent literals and macros naming string literals.
    pub fn string(&self, text: &str) -> (Vec<u8>, String) {
        let mut out = Vec::new();
        let mut rest = text.trim_start();
        loop {
            if rest.starts_with('"') {
                let (bytes, tail) = c_literal(rest);
                out.extend(bytes);
                rest = tail.trim_start();
            } else if rest.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
                let end = rest
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .unwrap_or(rest.len());
                let (bytes, tail) = self.string(self.macro_text(&rest[..end]));
                assert!(tail.is_empty(), "string macro {}", &rest[..end]);
                out.extend(bytes);
                rest = rest[end..].trim_start();
            } else {
                return (out, rest.to_owned());
            }
        }
    }

    /// An integer expression: literals, character literals, constants, macros, `-`, `|`, `<<`.
    pub fn number(&self, text: &str) -> i64 {
        let text = text.trim();
        let mut depth = 0;
        for (i, c) in text.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                '|' if depth == 0 => return self.number(&text[..i]) | self.number(&text[i + 1..]),
                _ => {}
            }
        }
        if let Some(inner) = text.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
            return self.number(inner);
        }
        if let Some((a, b)) = text.split_once("<<") {
            return self.number(a) << self.number(b);
        }
        if let Some(rest) = text.strip_prefix('-') {
            return -self.number(rest);
        }
        if text.starts_with('\'') {
            let (bytes, tail) = c_literal(text);
            assert!(
                bytes.len() == 1 && tail.is_empty(),
                "character literal {text}"
            );
            return i64::from(bytes[0]);
        }
        if let Ok(value) = text.trim_end_matches('L').parse() {
            return value;
        }
        if let Some(value) = self.constants.get(text) {
            return *value;
        }
        self.number(self.macro_text(text))
    }

    /// Adds the members of `typedef enum { ... } Name;` in `text`.
    pub fn enumeration(&mut self, text: &str, name: &str) {
        let end = text.find(&format!("}} {name};")).expect("enum");
        let start =
            text[..end].rfind("typedef enum {").expect("enum start") + "typedef enum {".len();
        let mut next = 0;
        for item in text[start..end]
            .lines()
            .map(|l| strip_comment(l).trim())
            .filter(|l| !l.is_empty())
        {
            let item = item.trim_end_matches(',');
            let (member, value) = match item.split_once('=') {
                Some((member, value)) => (member.trim(), self.number(value)),
                None => (item, next),
            };
            self.constants.insert(member.to_owned(), value);
            next = value + 1;
        }
    }
}

/// Rust bytes literal expression for a NUL-terminated C string.
pub fn rust_cstr(bytes: &[u8]) -> String {
    let mut out = String::from("b\"");
    for &b in bytes {
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            0x20..=0x7e => out.push(b as char),
            _ => write!(out, "\\x{b:02x}").unwrap(),
        }
    }
    out.push_str("\\0\".as_ptr().cast_mut()");
    out
}

fn opt_type_enum(opt_type: &str) -> &'static str {
    match opt_type {
        "boolean" => "kOptValTypeBoolean",
        "number" => "kOptValTypeNumber",
        "string" => "kOptValTypeString",
        other => panic!("unknown option type: {other}"),
    }
}

fn opt_scope_enum(scope: &str) -> &'static str {
    match scope {
        "global" => "kOptScopeGlobal",
        "buf" => "kOptScopeBuf",
        "win" => "kOptScopeWin",
        other => panic!("unknown option scope: {other}"),
    }
}

fn render_opt_val(val: &LuaValue, names: &OptionNames) -> String {
    match val {
        LuaValue::Bool(b) => {
            let kind = names.number("kOptValTypeBoolean");
            let num = i32::from(*b);
            format!("OptionValue {{ kind: {kind}, data: OptionData {{ boolean: {num} }} }}")
        }
        LuaValue::Int(n) => {
            let kind = names.number("kOptValTypeNumber");
            format!("OptionValue {{ kind: {kind}, data: OptionData {{ number: {n} }} }}")
        }
        LuaValue::Str(bytes) => {
            let kind = names.number("kOptValTypeString");
            format!(
                "OptionValue {{ kind: {kind}, data: OptionData {{ string: OptionString {{ data: {}, size: {} }} }} }}",
                rust_cstr(bytes),
                bytes.len()
            )
        }
        LuaValue::Call(func, args) if func == "macros" => {
            assert_eq!(args.len(), 2, "macros(expr, type)");
            let expr = match &args[0] {
                LuaValue::Str(b) => std::str::from_utf8(b).expect("macro expr utf-8"),
                other => panic!("macros arg 1: {other:?}"),
            };
            let ty = match &args[1] {
                LuaValue::Str(b) => std::str::from_utf8(b).expect("macro type utf-8"),
                other => panic!("macros arg 2: {other:?}"),
            };
            let kind = names.number(opt_type_enum(ty));
            match ty {
                "string" => {
                    let (bytes, rest) = names.string(expr);
                    assert!(rest.is_empty(), "macros string remainder: {rest}");
                    format!(
                        "OptionValue {{ kind: {kind}, data: OptionData {{ string: OptionString {{ data: {}, size: {} }} }} }}",
                        rust_cstr(&bytes),
                        bytes.len()
                    )
                }
                "number" => {
                    let num = names.number(expr);
                    format!("OptionValue {{ kind: {kind}, data: OptionData {{ number: {num} }} }}")
                }
                "boolean" => {
                    let num = match expr {
                        "true" => 1,
                        "false" => 0,
                        other => names.number(other),
                    };
                    format!("OptionValue {{ kind: {kind}, data: OptionData {{ boolean: {num} }} }}")
                }
                other => panic!("unknown macros type: {other}"),
            }
        }
        other => panic!("unsupported option default value: {other:?}"),
    }
}

/// Generates `OUT_DIR/options_table.rs` directly from `spec/options.lua`
/// and the native C headers in `native_dir`.
#[allow(dead_code)]
pub fn generate_options_table_from_lua(
    options_lua_src: &str,
    native_dir: &Path,
    plat: TargetPlatform,
) -> (String, Vec<PathBuf>) {
    generate_options_table_from_lua_with_resolver(
        options_lua_src,
        native_dir,
        plat,
        &super::symbol_resolver::DirectSymbolIndex::empty(),
    )
}

pub fn generate_options_table_from_lua_with_resolver(
    options_lua_src: &str,
    native_dir: &Path,
    plat: TargetPlatform,
    resolver: &super::symbol_resolver::DirectSymbolIndex,
) -> (String, Vec<PathBuf>) {
    let (table_rs, _ids_rs, watched) =
        generate_options_from_lua_with_resolver(options_lua_src, native_dir, plat, resolver);
    (table_rs, watched)
}

pub fn generate_options_from_lua_with_resolver(
    options_lua_src: &str,
    native_dir: &Path,
    plat: TargetPlatform,
    resolver: &super::symbol_resolver::DirectSymbolIndex,
) -> (String, String, Vec<PathBuf>) {
    let (names, watched) = OptionNames::load_native(native_dir, plat);

    let marker = "local options = ";
    let start = options_lua_src
        .find(marker)
        .expect("`local options = ` in options.lua");
    let mut parser = LuaParser::new_at(options_lua_src, start + marker.len());
    let root = parser.parse_table();
    let LuaValue::Table(opts_tbl) = root.get("options").expect("options.options") else {
        panic!("options.options must be a table");
    };

    let scope_slot_global = names.number("kOptScopeGlobal") as usize;
    let scope_slot_buf = names.number("kOptScopeBuf") as usize;
    let scope_slot_win = names.number("kOptScopeWin") as usize;
    let mut next_scope_idx = [0i64; 3];

    let mut variables: BTreeSet<String> = BTreeSet::new();
    let mut value_tables: Vec<(String, Vec<Vec<u8>>)> = Vec::new();
    let mut functions: BTreeMap<String, bool> = BTreeMap::new();
    let mut entries: Vec<BTreeMap<String, String>> = Vec::with_capacity(opts_tbl.list.len());
    let mut option_names: Vec<String> = Vec::with_capacity(opts_tbl.list.len());

    for (idx, item) in opts_tbl.list.iter().enumerate() {
        let LuaValue::Table(o) = item else {
            panic!("option entry {idx} must be a table");
        };
        let mut entry: BTreeMap<String, String> = BTreeMap::new();

        let full_name = o.get_str("full_name").expect("full_name");
        option_names.push(full_name.clone());
        let abbreviation = o.get_str("abbreviation");
        entry.insert("fullname".into(), rust_cstr(full_name.as_bytes()));
        if let Some(abbr) = &abbreviation {
            entry.insert("shortname".into(), rust_cstr(abbr.as_bytes()));
        }

        let opt_type = o.get_str("type").expect("type");
        entry.insert(
            "type".into(),
            names.number(opt_type_enum(&opt_type)).to_string(),
        );

        // Flags
        let mut flags: i64 = 0;
        if let Some(list_kind) = o.get_str("list") {
            let expr = match list_kind.as_str() {
                "comma" => "kOptFlagComma",
                "onecomma" => "kOptFlagOneComma",
                "commacolon" => "kOptFlagComma|kOptFlagColon",
                "onecommacolon" => "kOptFlagOneComma|kOptFlagColon",
                "flags" => "kOptFlagFlagList",
                "flagscomma" => "kOptFlagComma|kOptFlagFlagList",
                other => panic!("unknown list flag: {other}"),
            };
            flags |= names.number(expr);
        }
        if let Some(LuaValue::Table(redraw)) = o.get("redraw") {
            for r in &redraw.list {
                let LuaValue::Str(b) = r else {
                    panic!("redraw flag must be string");
                };
                let expr = match std::str::from_utf8(b).unwrap() {
                    "ui_option" => "kOptFlagUIOption",
                    "tabline" => "kOptFlagRedrTabl",
                    "statuslines" => "kOptFlagRedrStat",
                    "current_window" => "kOptFlagRedrWin",
                    "current_buffer" => "kOptFlagRedrBuf",
                    "all_windows" => "kOptFlagRedrAll",
                    "curswant" => "kOptFlagCurswant",
                    "highlight_only" => "kOptFlagHLOnly",
                    other => panic!("unknown redraw flag: {other}"),
                };
                flags |= names.number(expr);
            }
        }
        if let Some(expand) = o.get("expand") {
            match expand {
                LuaValue::Bool(false) | LuaValue::Nil => {}
                LuaValue::Str(b) if b == b"nodefault" => {
                    flags |= names.number("kOptFlagExpand|kOptFlagNoDefExp");
                }
                _ => {
                    flags |= names.number("kOptFlagExpand");
                }
            }
        }
        for (key, flag_name) in [
            ("nodefault", "kOptFlagNoDefault"),
            ("no_mkrc", "kOptFlagNoMkrc"),
            ("secure", "kOptFlagSecure"),
            ("gettext", "kOptFlagGettext"),
            ("noglob", "kOptFlagNoGlob"),
            ("normal_fname_chars", "kOptFlagNFname"),
            ("normal_dname_chars", "kOptFlagNDname"),
            ("pri_mkrc", "kOptFlagPriMkrc"),
            ("deny_duplicates", "kOptFlagNoDup"),
            ("modelineexpr", "kOptFlagMLE"),
            ("func", "kOptFlagFunc"),
        ] {
            if let Some(v) = o.get(key)
                && !matches!(v, LuaValue::Bool(false) | LuaValue::Nil)
            {
                flags |= names.number(flag_name);
            }
        }
        entry.insert("flags".into(), flags.to_string());

        // Scopes
        let LuaValue::Table(scope_tbl) = o.get("scope").expect("scope") else {
            panic!("scope must be table");
        };
        let scopes: Vec<String> = scope_tbl
            .list
            .iter()
            .map(|v| match v {
                LuaValue::Str(b) => String::from_utf8(b.clone()).expect("scope utf-8"),
                other => panic!("scope item: {other:?}"),
            })
            .collect();
        let mut scope_flags: i64 = 0;
        for s in &scopes {
            scope_flags |= 1 << names.number(opt_scope_enum(s));
        }
        entry.insert("scope_flags".into(), scope_flags.to_string());

        let mut scope_idx = [-1i64; 3];
        for (slot, s_name) in [
            (scope_slot_global, "global"),
            (scope_slot_buf, "buf"),
            (scope_slot_win, "win"),
        ] {
            if scopes.iter().any(|s| s == s_name) {
                scope_idx[slot] = next_scope_idx[slot];
                next_scope_idx[slot] += 1;
            }
        }
        entry.insert(
            "scope_idx".into(),
            format!("[{}, {}, {}]", scope_idx[0], scope_idx[1], scope_idx[2]),
        );

        // Values
        let has_values = if let Some(LuaValue::Table(vals)) = o.get("values") {
            let abbr = abbreviation.as_deref().unwrap_or(&full_name);
            let vname = push_value_tables(&mut value_tables, abbr, None, vals);
            entry.insert("values".into(), vname);
            true
        } else {
            false
        };

        // flags_var
        if let Some(fv) = o.get_str("flags_varname") {
            let expr = if resolver.has_any_statics() && !resolver.is_sync_cell_static(&fv) {
                // A typed `OptionFlags` word: `bkc_flags` is `editor_globals::BKC_FLAGS`.
                format!(
                    "reovim_base::editor_globals::{}.as_ptr()",
                    fv.to_ascii_uppercase()
                )
            } else {
                variables.insert(fv.clone());
                static_mut_ptr_expr(&fv, resolver)
            };
            entry.insert("flags_var".into(), expr);
        } else {
            entry.insert("flags_var".into(), "ptr::null_mut()".into());
        }

        // enable_if branch
        let enabled = match o.get_str("enable_if") {
            Some(cond) => plat
                .eval(&cond)
                .unwrap_or_else(|| panic!("undecided enable_if condition: {cond}")),
            None => true,
        };
        if enabled {
            let is_window_local = scopes.len() == 1 && scopes[0] == "win";
            let immutable = o.get_bool("immutable").unwrap_or(false);
            if is_window_local {
                entry.insert("var".into(), "ptr::null_mut()".into());
            } else if let Some(varname) = o.get_str("varname") {
                let expr = if resolver.has_any_statics()
                    && !resolver.is_sync_cell_static(&varname)
                    && varname != "p_vfile"
                {
                    // Typed storage: `p_ai` is `option_values::AUTOINDENT`.
                    format!(
                        "reovim_base::option_values::{}.as_ptr().cast()",
                        full_name.to_ascii_uppercase()
                    )
                } else {
                    variables.insert(varname.clone());
                    static_mut_ptr_expr(&varname, resolver)
                };
                entry.insert("var".into(), expr);
            } else if immutable {
                entry.insert(
                    "var".into(),
                    format!("unsafe {{ (&raw mut OPTIONS[{idx}].def_val.data).cast() }}"),
                );
            } else {
                panic!("Option {full_name} must be immutable or have a variable");
            }
            entry.insert("immutable".into(), immutable.to_string());

            // preprocess(o): default cb / expand_cb when `values` is present.
            let cb = o
                .get_str("cb")
                .or_else(|| has_values.then(|| "did_set_str_generic".to_owned()));
            let expand_cb = o
                .get_str("expand_cb")
                .or_else(|| has_values.then(|| "expand_set_str_generic".to_owned()));
            if let Some(cb) = cb {
                functions.insert(cb.clone(), true);
                entry.insert("opt_did_set_cb".into(), format!("Some({cb})"));
            } else {
                entry.insert("opt_did_set_cb".into(), "None".into());
            }
            if let Some(ecb) = expand_cb {
                functions.insert(ecb.clone(), false);
                entry.insert("opt_expand_cb".into(), format!("Some({ecb})"));
            } else {
                entry.insert("opt_expand_cb".into(), "None".into());
            }
        } else {
            entry.insert(
                "var".into(),
                format!("unsafe {{ (&raw mut OPTIONS[{idx}].def_val.data).cast() }}"),
            );
            entry.insert("immutable".into(), "true".into());
        }

        // def_val
        if let Some(def) = o.get("defaults") {
            let selected = match def {
                LuaValue::Table(dtbl) => {
                    if let Some(cond) = dtbl.get_str("condition") {
                        let active = plat
                            .eval(&cond)
                            .unwrap_or_else(|| panic!("undecided defaults condition: {cond}"));
                        if active {
                            Some(dtbl.get("if_true").expect("defaults.if_true"))
                        } else {
                            dtbl.get("if_false")
                        }
                    } else {
                        Some(dtbl.get("if_true").expect("defaults.if_true"))
                    }
                }
                scalar => Some(scalar),
            };
            if let Some(val) = selected {
                entry.insert("def_val".into(), render_opt_val(val, &names));
            }
        }

        entries.push(entry);
    }

    let mut code = render_options_rs_with_resolver(entries, &variables, &functions, resolver);
    code.push_str(&render_value_tables(&value_tables));
    (code, render_option_ids_rs(&option_names), watched)
}

/// Collects an option's `values` list (and, for `{ 'name:', { ... } }` items, the
/// sub-value list `opt_<abbr>_<name>_values`, as `gen_options.lua` does) into
/// `tables`; returns the static name of the option's own list.
fn push_value_tables(
    tables: &mut Vec<(String, Vec<Vec<u8>>)>,
    abbr: &str,
    sub: Option<&[u8]>,
    vals: &LuaTable,
) -> String {
    let name = match sub {
        None => format!("OPT_{}_VALUES", abbr.to_ascii_uppercase()),
        Some(item) => {
            let item = std::str::from_utf8(item).expect("ASCII value name");
            let item = item.strip_suffix(':').unwrap_or(item);
            format!(
                "OPT_{}_{}_VALUES",
                abbr.to_ascii_uppercase(),
                item.to_ascii_uppercase()
            )
        }
    };
    // Like gen_options.lua: the option's own list first, then its sub-value lists.
    let slot = tables.len();
    tables.push((name.clone(), Vec::with_capacity(vals.list.len())));
    for value in &vals.list {
        let text = match value {
            LuaValue::Str(text) => text,
            LuaValue::Table(pair) => {
                let [LuaValue::Str(text), LuaValue::Table(subvals)] = pair.list.as_slice() else {
                    panic!("option {abbr}: values item must be a string or {{ name, {{ ... }} }}");
                };
                push_value_tables(tables, abbr, Some(text), subvals);
                text
            }
            other => panic!("option {abbr}: unexpected values item {other:?}"),
        };
        tables[slot].1.push(text.clone());
    }
    name
}

/// Renders every collected `values` list as a `&[&CStr]` static (C `opt_*_values[]`).
pub fn render_value_tables(tables: &[(String, Vec<Vec<u8>>)]) -> String {
    let mut code = String::new();
    for (name, values) in tables {
        let mut literals = Vec::with_capacity(values.len());
        for value in values {
            assert!(
                value
                    .iter()
                    .all(|&b| (0x20..=0x7e).contains(&b) && b != b'"' && b != b'\\'),
                "{name}: value {value:?} needs escaping"
            );
            literals.push(format!("c\"{}\"", String::from_utf8_lossy(value)));
        }
        writeln!(
            code,
            "pub(crate) static {name}: &[&CStr] = &[{}];",
            literals.join(", ")
        )
        .unwrap();
    }
    code
}

/// Renders `OUT_DIR/option_ids.rs`: `K_OPT_INVALID`, `K_OPT_<UPPER_FULL_NAME>`
/// option indices matching `OPTIONS[idx]`, and `K_OPT_COUNT`.
pub fn render_option_ids_rs(option_names: &[String]) -> String {
    let mut code = String::from("pub const K_OPT_INVALID: i32 = -1;\n");
    for (idx, full_name) in option_names.iter().enumerate() {
        let upper = full_name.to_ascii_uppercase();
        writeln!(code, "pub const K_OPT_{upper}: i32 = {idx};").unwrap();
    }
    writeln!(
        code,
        "pub const K_OPT_COUNT: usize = {};",
        option_names.len()
    )
    .unwrap();
    code
}

#[allow(dead_code)]
pub fn render_options_rs(
    entries: Vec<BTreeMap<String, String>>,
    variables: &BTreeSet<String>,
    functions: &BTreeMap<String, bool>,
) -> String {
    render_options_rs_with_resolver(
        entries,
        variables,
        functions,
        &super::symbol_resolver::DirectSymbolIndex::empty(),
    )
}

fn static_mut_ptr_expr(name: &str, resolver: &super::symbol_resolver::DirectSymbolIndex) -> String {
    if resolver.is_sync_cell_static(name) || (name == "p_vfile" && resolver.has_any_statics()) {
        format!("{name}.get().cast()")
    } else {
        format!("(&raw mut {name}).cast()")
    }
}

pub fn render_options_rs_with_resolver(
    entries: Vec<BTreeMap<String, String>>,
    variables: &BTreeSet<String>,
    functions: &BTreeMap<String, bool>,
    resolver: &super::symbol_resolver::DirectSymbolIndex,
) -> String {
    let mut direct_uses = BTreeSet::new();
    let mut extern_vars = Vec::new();
    for name in variables {
        if let Some(u) = resolver.resolve_static(name) {
            direct_uses.insert(u);
        } else if name == "p_vfile" && resolver.has_any_statics() {
            // `p_vfile` lives in `option_retired.rs`, the parent module of
            // `mod table` where `options_table.rs` is included (`use super::*;`).
            direct_uses.insert("use super::p_vfile;".to_owned());
        } else {
            extern_vars.push(name.as_str());
        }
    }
    let mut extern_fns = Vec::new();
    for (name, did_set) in functions {
        let matched = if *did_set {
            resolver.resolve_fn_with_sig(name, "C", &["*mut OptionSet"], "*const u8")
        } else {
            resolver.resolve_fn_with_sig(
                name,
                "C",
                &["*mut c_void", "*mut i32", "*mut *mut *mut u8"],
                "i32",
            )
        };
        if let Some(sym) = matched {
            direct_uses.insert(sym.use_stmt(name));
        } else {
            extern_fns.push((name.as_str(), *did_set));
        }
    }

    let mut code = super::symbol_resolver::render_sorted_uses(&direct_uses);
    if !extern_vars.is_empty() || !extern_fns.is_empty() {
        code.push_str("#[allow(clashing_extern_declarations)]\nunsafe extern \"C\" {\n");
        for name in &extern_vars {
            writeln!(code, "    static mut {name}: u8;").unwrap();
        }
        for (name, did_set) in &extern_fns {
            if *did_set {
                writeln!(code, "    fn {name}(args: *mut OptionSet) -> *const u8;").unwrap();
            } else {
                writeln!(
                    code,
                    "    fn {name}(args: *mut c_void, count: *mut i32, matches: *mut *mut *mut u8) -> i32;"
                )
                .unwrap();
            }
        }
        code.push_str("}\n");
    }
    writeln!(
        code,
        "#[allow(clippy::manual_c_str_literals)]\npub(super) static mut OPTIONS: [VimOption; {}] = [",
        entries.len()
    )
    .unwrap();
    let defaults = [
        ("fullname", "ptr::null_mut()"),
        ("shortname", "ptr::null_mut()"),
        ("flags", "0"),
        ("type", "0"),
        ("scope_flags", "0"),
        ("var", "ptr::null_mut()"),
        ("flags_var", "ptr::null_mut()"),
        ("scope_idx", "[0, 0, 0]"),
        ("immutable", "false"),
        ("values", "&[]"),
        ("opt_did_set_cb", "None"),
        ("opt_expand_cb", "None"),
        (
            "def_val",
            "OptionValue { kind: 0, data: OptionData { number: 0 } }",
        ),
    ];
    for mut entry in entries {
        code.push_str("    VimOption {\n");
        for (field, default) in defaults {
            let value = entry.remove(field).unwrap_or_else(|| default.to_owned());
            let field = if field == "type" { "kind" } else { field };
            writeln!(code, "        {field}: {value},").unwrap();
        }
        assert!(entry.is_empty(), "unhandled options[] fields {entry:?}");
        code.push_str(
            "        script_ctx: OptionContext { id: 0, sequence: 0, line: 0, channel: 0 },\n    },\n",
        );
    }
    code.push_str("];\n");
    code
}
