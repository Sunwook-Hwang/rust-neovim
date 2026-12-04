//! Pure-Rust build-time code generator for `upstream/neovim/runtime/lua/vim/filetype.lua`.
//!
//! Extracts the `extension`, `filename`, and `pattern` tables bounded by
//! `-- BEGIN {EXTENSION,FILENAME,PATTERN}` / `-- END {EXTENSION,FILENAME,PATTERN}` markers
//! and emits static Rust lookup tables (`EXTENSION_RULES`, `FILENAME_RULES`,
//! `PATTERN_PARENTS`, `PATTERN_POS`, `PATTERN_NEG`).

use std::collections::BTreeMap;
use std::fmt::Write as _;

/// A parsed step inside `detect_seq(...)`.
#[derive(Debug, Clone, PartialEq, Eq)]
enum SeqStepSpec {
    Static(String),
    Detect(String),
}

/// A parsed rule action from `filetype.lua`.
#[derive(Debug, Clone, PartialEq, Eq)]
enum RuleActionSpec {
    Static(String),
    Detect(String),
    NoExt,
    Line1 {
        pat: String,
        on_match: Option<String>,
        on_miss: Option<String>,
    },
    Seq(Vec<SeqStepSpec>),
    StarSetfStatic(String),
    StarSetfDetect(String),
}

/// A parsed pattern table entry.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PatternEntry {
    parent_idx: usize,
    pattern: String,
    action: RuleActionSpec,
    priority: i32,
    order: usize,
}

/// Generated table counts for diagnostics and tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FiletypeTableStats {
    pub extensions: usize,
    pub filenames: usize,
    pub pattern_parents: usize,
    pub pattern_pos: usize,
    pub pattern_neg: usize,
}

/// Parses `upstream/neovim/runtime/lua/vim/filetype.lua` and generates static Rust
/// filetype lookup tables.
pub fn generate_filetype_tables(filetype_lua_src: &str) -> String {
    let (out, _stats) = generate_filetype_tables_with_stats(filetype_lua_src);
    out
}

/// Same as [`generate_filetype_tables`], also returning entry counts.
pub fn generate_filetype_tables_with_stats(filetype_lua_src: &str) -> (String, FiletypeTableStats) {
    let ext_slice = extract_marked_section(filetype_lua_src, "EXTENSION");
    let fname_slice = extract_marked_section(filetype_lua_src, "FILENAME");
    let pat_slice = extract_marked_section(filetype_lua_src, "PATTERN");

    let ext_entries = parse_flat_table(ext_slice, SectionKind::Extension);
    let fname_entries = parse_flat_table(fname_slice, SectionKind::Filename);
    let (parents, patterns) = parse_pattern_table(pat_slice);

    let mut pos: Vec<PatternEntry> = Vec::new();
    let mut neg: Vec<PatternEntry> = Vec::new();
    for entry in patterns {
        if entry.priority >= 0 {
            pos.push(entry);
        } else {
            neg.push(entry);
        }
    }
    pos.sort_by(|a, b| b.priority.cmp(&a.priority).then(a.order.cmp(&b.order)));
    neg.sort_by(|a, b| b.priority.cmp(&a.priority).then(a.order.cmp(&b.order)));

    let stats = FiletypeTableStats {
        extensions: ext_entries.len(),
        filenames: fname_entries.len(),
        pattern_parents: parents.len(),
        pattern_pos: pos.len(),
        pattern_neg: neg.len(),
    };

    let mut out = String::with_capacity(256 * 1024);
    out.push_str(
        "// @generated from upstream/neovim/runtime/lua/vim/filetype.lua by build_codegen/filetype.rs\n",
    );
    out.push_str("// Do not edit manually.\n\n");
    out.push_str(
        "use super::detect::{DetectFn, PatternMeta, PatternRule, RuleAction, SeqStep};\n\n",
    );

    // EXTENSION_RULES (sorted by key for binary search)
    out.push_str("pub static EXTENSION_RULES: &[(&str, RuleAction)] = &[\n");
    for (key, action) in &ext_entries {
        let _ = writeln!(out, "    ({}, {}),", rust_str(key), emit_action(action));
    }
    out.push_str("];\n\n");

    // FILENAME_RULES (sorted by key for binary search)
    out.push_str("pub static FILENAME_RULES: &[(&str, RuleAction)] = &[\n");
    for (key, action) in &fname_entries {
        let _ = writeln!(out, "    ({}, {}),", rust_str(key), emit_action(action));
    }
    out.push_str("];\n\n");

    // PATTERN_PARENTS
    out.push_str("pub static PATTERN_PARENTS: &[PatternMeta] = &[\n");
    for parent in &parents {
        let has_env = has_env_var(parent);
        let has_slash = parent.contains('/');
        let _ = writeln!(
            out,
            "    PatternMeta {{ pattern: {}, has_env: {has_env}, has_slash: {has_slash} }},",
            rust_str(parent)
        );
    }
    out.push_str("];\n\n");

    // PATTERN_POS
    out.push_str("pub static PATTERN_POS: &[PatternRule] = &[\n");
    for entry in &pos {
        emit_pattern_rule(&mut out, entry);
    }
    out.push_str("];\n\n");

    // PATTERN_NEG
    out.push_str("pub static PATTERN_NEG: &[PatternRule] = &[\n");
    for entry in &neg {
        emit_pattern_rule(&mut out, entry);
    }
    out.push_str("];\n");

    (out, stats)
}

fn emit_pattern_rule(out: &mut String, entry: &PatternEntry) {
    let has_env = has_env_var(&entry.pattern);
    let has_slash = entry.pattern.contains('/');
    let prio_expr = match entry.priority {
        i32::MIN => "i32::MIN".to_owned(),
        p if p == i32::MIN + 1 => "i32::MIN + 1".to_owned(),
        p => p.to_string(),
    };
    let _ = writeln!(
        out,
        "    PatternRule {{ parent_idx: {}, pattern: {}, has_env: {has_env}, has_slash: {has_slash}, action: {}, priority: {prio_expr} }},",
        entry.parent_idx,
        rust_str(&entry.pattern),
        emit_action(&entry.action),
    );
}

fn has_env_var(pat: &str) -> bool {
    let bytes = pat.as_bytes();
    let mut i = 0;
    while i + 2 < bytes.len() {
        if bytes[i] == b'$' && bytes[i + 1] == b'{' {
            if let Some(close) = pat[i + 2..].find('}') {
                if close > 0 {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

fn emit_action(action: &RuleActionSpec) -> String {
    match action {
        RuleActionSpec::Static(ft) => format!("RuleAction::Static({})", rust_str(ft)),
        RuleActionSpec::Detect(name) => format!("RuleAction::Detect(DetectFn::{name})"),
        RuleActionSpec::NoExt => "RuleAction::NoExt".to_owned(),
        RuleActionSpec::Line1 {
            pat,
            on_match,
            on_miss,
        } => {
            let a = match on_match {
                Some(s) => format!("Some({})", rust_str(s)),
                None => "None".to_owned(),
            };
            let b = match on_miss {
                Some(s) => format!("Some({})", rust_str(s)),
                None => "None".to_owned(),
            };
            format!(
                "RuleAction::Line1 {{ pat: {}, on_match: {a}, on_miss: {b} }}",
                rust_str(pat)
            )
        }
        RuleActionSpec::Seq(steps) => {
            let mut s = String::from("RuleAction::Seq(&[");
            for (idx, step) in steps.iter().enumerate() {
                if idx > 0 {
                    s.push_str(", ");
                }
                match step {
                    SeqStepSpec::Static(ft) => {
                        let _ = write!(s, "SeqStep::Static({})", rust_str(ft));
                    }
                    SeqStepSpec::Detect(name) => {
                        let _ = write!(s, "SeqStep::Detect(DetectFn::{name})");
                    }
                }
            }
            s.push_str("])");
            s
        }
        RuleActionSpec::StarSetfStatic(ft) => {
            format!("RuleAction::StarSetfStatic({})", rust_str(ft))
        }
        RuleActionSpec::StarSetfDetect(name) => {
            format!("RuleAction::StarSetfDetect(DetectFn::{name})")
        }
    }
}

fn rust_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\0' => out.push_str("\\0"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{{{:x}}}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn extract_marked_section<'a>(src: &'a str, name: &str) -> &'a str {
    let begin_marker = format!("-- BEGIN {name}");
    let end_marker = format!("-- END {name}");
    let start = src
        .find(&begin_marker)
        .unwrap_or_else(|| panic!("missing marker `{begin_marker}` in filetype.lua"))
        + begin_marker.len();
    let end = src[start..]
        .find(&end_marker)
        .unwrap_or_else(|| panic!("missing marker `{end_marker}` in filetype.lua"))
        + start;
    &src[start..end]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SectionKind {
    Extension,
    Filename,
    Pattern,
}

fn parse_flat_table(src: &str, section: SectionKind) -> BTreeMap<String, RuleActionSpec> {
    let mut lexer = LuaLexer::new(src);
    let mut map = BTreeMap::new();
    while !lexer.is_eof() {
        lexer.skip_ws_and_comments();
        if lexer.is_eof() {
            break;
        }
        let key = lexer.parse_table_key();
        lexer.expect_char('=');
        let (action, _prio) = lexer.parse_rule_value(section, &key);
        lexer.consume_optional_separator();
        map.insert(key, action);
    }
    map
}

fn parse_pattern_table(src: &str) -> (Vec<String>, Vec<PatternEntry>) {
    let mut lexer = LuaLexer::new(src);
    let mut parents: Vec<String> = Vec::new();
    let mut entries: Vec<PatternEntry> = Vec::new();
    let mut order = 0usize;

    while !lexer.is_eof() {
        lexer.skip_ws_and_comments();
        if lexer.is_eof() {
            break;
        }
        let parent = lexer.parse_table_key();
        let parent_idx = parents.len();
        parents.push(parent);
        lexer.expect_char('=');
        lexer.expect_char('{');
        loop {
            lexer.skip_ws_and_comments();
            if lexer.peek_char() == Some('}') {
                lexer.advance();
                break;
            }
            let pat = lexer.parse_table_key();
            lexer.expect_char('=');
            let (action, priority) = lexer.parse_rule_value(SectionKind::Pattern, &pat);
            lexer.consume_optional_separator();
            entries.push(PatternEntry {
                parent_idx,
                pattern: pat,
                action,
                priority,
                order,
            });
            order += 1;
        }
        lexer.consume_optional_separator();
    }

    (parents, entries)
}

fn detect_fn_variant(lua_name: &str) -> String {
    let mut out = String::with_capacity(lua_name.len());
    for part in lua_name.split('_') {
        if part.is_empty() {
            continue;
        }
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.push_str(chars.as_str());
        }
    }
    out
}

fn inline_detect_variant(section: SectionKind, key: &str, in_starsetf: bool) -> &'static str {
    match (section, key, in_starsetf) {
        (SectionKind::Extension, "asa", false) => "InlineAsa",
        (SectionKind::Extension, "btm", false) => "InlineBtm",
        (SectionKind::Extension, "hook", false) => "InlineHook",
        (SectionKind::Extension, "tcsh", false) => "InlineTcsh",
        (SectionKind::Extension, "in", false) => "InlineIn",
        (SectionKind::Filename, "printcap", false) => "InlinePrintcap",
        (SectionKind::Filename, "termcap", false) => "InlineTermcap",
        (SectionKind::Pattern, "/etc/modutils/", true) => "InlineModutils",
        (SectionKind::Pattern, "/doc/.*%.txt$", false) => "InlineDocTxt",
        (SectionKind::Pattern, "^pacman%.log", true) => "InlinePacmanLog",
        (SectionKind::Pattern, "printcap", true) => "InlinePrintcapStar",
        (SectionKind::Pattern, "termcap", true) => "InlineTermcapStar",
        (SectionKind::Pattern, "~$", false) => "InlineTilde",
        _ => panic!(
            "unrecognized inline function in filetype.lua: section={section:?}, key={key:?}, starsetf={in_starsetf}"
        ),
    }
}

struct LuaLexer<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> LuaLexer<'a> {
    fn new(src: &'a str) -> Self {
        Self { src, pos: 0 }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.src.len()
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn peek_char(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.peek_char()?;
        self.pos += ch.len_utf8();
        Some(ch)
    }

    fn starts_with(&self, s: &str) -> bool {
        self.rest().starts_with(s)
    }

    fn skip_ws_and_comments(&mut self) {
        loop {
            while let Some(ch) = self.peek_char() {
                if ch.is_ascii_whitespace() {
                    self.advance();
                } else {
                    break;
                }
            }
            if self.starts_with("--") {
                self.pos += 2;
                if let Some(eq_count) = self.check_long_bracket_open() {
                    self.skip_long_string_body(eq_count);
                } else {
                    while let Some(ch) = self.advance() {
                        if ch == '\n' {
                            break;
                        }
                    }
                }
            } else {
                break;
            }
        }
    }

    fn check_long_bracket_open(&self) -> Option<usize> {
        let bytes = self.rest().as_bytes();
        if bytes.first() != Some(&b'[') {
            return None;
        }
        let mut i = 1;
        while i < bytes.len() && bytes[i] == b'=' {
            i += 1;
        }
        if bytes.get(i) == Some(&b'[') {
            Some(i - 1)
        } else {
            None
        }
    }

    fn skip_long_string_body(&mut self, eq_count: usize) -> String {
        // Consume `[===...[`
        self.pos += 2 + eq_count;
        if self.starts_with("\r\n") {
            self.pos += 2;
        } else if self.starts_with("\n") {
            self.pos += 1;
        }
        let close = format!("]{}]", "=".repeat(eq_count));
        let start = self.pos;
        let end_rel = self
            .rest()
            .find(&close)
            .expect("unterminated Lua long bracket");
        let content = self.rest()[..end_rel].to_owned();
        self.pos = start + end_rel + close.len();
        content
    }

    fn expect_char(&mut self, expected: char) {
        self.skip_ws_and_comments();
        let got = self.advance();
        assert_eq!(
            got,
            Some(expected),
            "expected `{expected}` at byte {}, near {:?}",
            self.pos,
            &self.rest()[..self.rest().len().min(40)]
        );
    }

    fn consume_optional_separator(&mut self) {
        self.skip_ws_and_comments();
        if matches!(self.peek_char(), Some(',') | Some(';')) {
            self.advance();
        }
    }

    fn parse_ident(&mut self) -> String {
        self.skip_ws_and_comments();
        let start = self.pos;
        while let Some(ch) = self.peek_char() {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                self.advance();
            } else {
                break;
            }
        }
        assert!(
            self.pos > start,
            "expected identifier at byte {}, near {:?}",
            self.pos,
            &self.rest()[..self.rest().len().min(40)]
        );
        self.src[start..self.pos].to_owned()
    }

    fn parse_string_literal(&mut self) -> String {
        self.skip_ws_and_comments();
        if let Some(eq_count) = self.check_long_bracket_open() {
            return self.skip_long_string_body(eq_count);
        }
        let quote = self.advance().expect("expected string quote");
        assert!(
            quote == '\'' || quote == '"',
            "expected quote at byte {}, got {quote:?}",
            self.pos
        );
        let mut out = String::new();
        while let Some(ch) = self.advance() {
            if ch == quote {
                return out;
            }
            if ch == '\\' {
                let esc = self.advance().expect("unterminated escape");
                match esc {
                    'a' => out.push('\x07'),
                    'b' => out.push('\x08'),
                    'f' => out.push('\x0c'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'v' => out.push('\x0b'),
                    '\\' => out.push('\\'),
                    '\'' => out.push('\''),
                    '"' => out.push('"'),
                    '\n' => out.push('\n'),
                    d if d.is_ascii_digit() => {
                        let mut val = (d as u32) - ('0' as u32);
                        for _ in 0..2 {
                            if let Some(next_d) = self.peek_char() {
                                if next_d.is_ascii_digit() {
                                    self.advance();
                                    val = val * 10 + ((next_d as u32) - ('0' as u32));
                                    continue;
                                }
                            }
                            break;
                        }
                        out.push(char::from_u32(val).expect("valid decimal escape"));
                    }
                    other => out.push(other),
                }
            } else {
                out.push(ch);
            }
        }
        panic!("unterminated string literal");
    }

    /// Parses a string expression supporting `..` concatenation and `string.rep(str, n)`.
    fn parse_string_expr(&mut self) -> String {
        let mut acc = self.parse_string_atom();
        loop {
            self.skip_ws_and_comments();
            if self.starts_with("..") {
                self.pos += 2;
                acc.push_str(&self.parse_string_atom());
            } else {
                break;
            }
        }
        acc
    }

    fn parse_string_atom(&mut self) -> String {
        self.skip_ws_and_comments();
        if matches!(self.peek_char(), Some('\'') | Some('"'))
            || self.check_long_bracket_open().is_some()
        {
            return self.parse_string_literal();
        }
        let ident = self.parse_ident();
        if ident == "string" {
            self.expect_char('.');
            let method = self.parse_ident();
            assert_eq!(method, "rep", "only string.rep is supported in keys");
            self.expect_char('(');
            let s = self.parse_string_expr();
            self.expect_char(',');
            let n = self.parse_i32_expr();
            self.expect_char(')');
            assert!(n >= 0, "negative string.rep count");
            return s.repeat(n as usize);
        }
        panic!("unexpected token `{ident}` in string expression");
    }

    fn parse_table_key(&mut self) -> String {
        self.skip_ws_and_comments();
        if self.peek_char() == Some('[') && self.check_long_bracket_open().is_none() {
            self.advance();
            let key = self.parse_string_expr();
            self.expect_char(']');
            key
        } else {
            self.parse_ident()
        }
    }

    fn parse_i32_expr(&mut self) -> i32 {
        let mut val = self.parse_i32_atom();
        loop {
            self.skip_ws_and_comments();
            if self.peek_char() == Some('+') {
                self.advance();
                let rhs = self.parse_i32_atom();
                val = val.saturating_add(rhs);
            } else if self.peek_char() == Some('-') {
                self.advance();
                let rhs = self.parse_i32_atom();
                val = val.saturating_sub(rhs);
            } else {
                break;
            }
        }
        val
    }

    fn parse_i32_atom(&mut self) -> i32 {
        self.skip_ws_and_comments();
        let neg = if self.peek_char() == Some('-') {
            self.advance();
            self.skip_ws_and_comments();
            true
        } else {
            false
        };

        if self.starts_with("math.huge") {
            self.pos += "math.huge".len();
            return if neg { i32::MIN } else { i32::MAX };
        }

        let start = self.pos;
        while let Some(ch) = self.peek_char() {
            if ch.is_ascii_digit() {
                self.advance();
            } else {
                break;
            }
        }
        assert!(
            self.pos > start,
            "expected integer expression at byte {}, near {:?}",
            self.pos,
            &self.rest()[..self.rest().len().min(40)]
        );
        let n: i32 = self.src[start..self.pos]
            .parse()
            .expect("valid i32 literal");
        if neg { -n } else { n }
    }

    /// Skips a Lua `function(...) ... end` block, tracking nested `function`/`if`/`for`/`while`/`do`..`end`.
    fn skip_function_body(&mut self) {
        self.expect_char('(');
        let mut paren_depth = 1usize;
        while paren_depth > 0 {
            self.skip_ws_and_comments();
            match self.advance() {
                Some('(') => paren_depth += 1,
                Some(')') => paren_depth -= 1,
                Some(_) => {}
                None => panic!("unterminated function parameter list"),
            }
        }

        let mut block_depth = 1usize;
        while block_depth > 0 {
            self.skip_ws_and_comments();
            if self.is_eof() {
                panic!("unterminated function body");
            }
            if matches!(self.peek_char(), Some('\'') | Some('"'))
                || self.check_long_bracket_open().is_some()
            {
                let _ = self.parse_string_literal();
                continue;
            }
            if let Some(ch) = self.peek_char() {
                if ch.is_ascii_alphabetic() || ch == '_' {
                    let word = self.parse_ident();
                    match word.as_str() {
                        "function" | "if" | "for" | "while" | "repeat" => block_depth += 1,
                        "do" => {
                            // `for ... do` and `while ... do` already incremented on `for`/`while`,
                            // so only standalone `do` increments; in filetype.lua inline functions
                            // there are no standalone `do` blocks.
                        }
                        "end" | "until" => block_depth -= 1,
                        _ => {}
                    }
                    continue;
                }
            }
            self.advance();
        }
    }

    fn parse_rule_value(&mut self, section: SectionKind, key: &str) -> (RuleActionSpec, i32) {
        self.skip_ws_and_comments();
        // String literal
        if matches!(self.peek_char(), Some('\'') | Some('"'))
            || self.check_long_bracket_open().is_some()
        {
            return (RuleActionSpec::Static(self.parse_string_expr()), 0);
        }

        // Table `{ inner, { priority = N } }`
        if self.peek_char() == Some('{') {
            self.advance();
            let (inner_action, mut priority) = self.parse_rule_value(section, key);
            self.consume_optional_separator();
            self.skip_ws_and_comments();
            if self.peek_char() == Some('{') {
                self.advance();
                loop {
                    self.skip_ws_and_comments();
                    if self.peek_char() == Some('}') {
                        self.advance();
                        break;
                    }
                    let opt_key = self.parse_ident();
                    self.expect_char('=');
                    assert_eq!(opt_key, "priority", "unexpected option key `{opt_key}`");
                    priority = self.parse_i32_expr();
                    self.consume_optional_separator();
                }
                self.consume_optional_separator();
            }
            self.expect_char('}');
            return (inner_action, priority);
        }

        let ident = self.parse_ident();
        match ident.as_str() {
            "detect" => {
                self.expect_char('.');
                let func = self.parse_ident();
                (RuleActionSpec::Detect(detect_fn_variant(&func)), 0)
            }
            "detect_noext" => (RuleActionSpec::NoExt, 0),
            "detect_rc" => (RuleActionSpec::Detect("Rc".to_owned()), 0),
            "detect_apache" => (
                RuleActionSpec::StarSetfStatic("apache".to_owned()),
                i32::MIN,
            ),
            "detect_muttrc" => (
                RuleActionSpec::StarSetfStatic("muttrc".to_owned()),
                i32::MIN,
            ),
            "detect_neomuttrc" => (
                RuleActionSpec::StarSetfStatic("neomuttrc".to_owned()),
                i32::MIN,
            ),
            "detect_xkb" => (RuleActionSpec::StarSetfStatic("xkb".to_owned()), i32::MIN),
            "starsetf" => {
                self.expect_char('(');
                self.skip_ws_and_comments();
                let action = if matches!(self.peek_char(), Some('\'') | Some('"'))
                    || self.check_long_bracket_open().is_some()
                {
                    RuleActionSpec::StarSetfStatic(self.parse_string_expr())
                } else {
                    let inner_ident = self.parse_ident();
                    match inner_ident.as_str() {
                        "detect" => {
                            self.expect_char('.');
                            let func = self.parse_ident();
                            RuleActionSpec::StarSetfDetect(detect_fn_variant(&func))
                        }
                        "function" => {
                            self.skip_function_body();
                            RuleActionSpec::StarSetfDetect(
                                inline_detect_variant(section, key, true).to_owned(),
                            )
                        }
                        other => panic!("unexpected starsetf argument `{other}`"),
                    }
                };
                self.skip_ws_and_comments();
                let priority = if self.peek_char() == Some(',') {
                    self.advance();
                    self.parse_i32_expr()
                } else {
                    i32::MIN
                };
                self.expect_char(')');
                (action, priority)
            }
            "detect_line1" => {
                self.expect_char('(');
                let pat = self.parse_string_expr();
                self.expect_char(',');
                let on_match = self.parse_optional_string();
                self.expect_char(',');
                let on_miss = self.parse_optional_string();
                self.expect_char(')');
                (
                    RuleActionSpec::Line1 {
                        pat,
                        on_match,
                        on_miss,
                    },
                    0,
                )
            }
            "detect_seq" => {
                self.expect_char('(');
                let mut steps = Vec::new();
                loop {
                    self.skip_ws_and_comments();
                    if self.peek_char() == Some(')') {
                        self.advance();
                        break;
                    }
                    if matches!(self.peek_char(), Some('\'') | Some('"'))
                        || self.check_long_bracket_open().is_some()
                    {
                        steps.push(SeqStepSpec::Static(self.parse_string_expr()));
                    } else {
                        let step_ident = self.parse_ident();
                        assert_eq!(step_ident, "detect", "expected detect.* in detect_seq");
                        self.expect_char('.');
                        let func = self.parse_ident();
                        steps.push(SeqStepSpec::Detect(detect_fn_variant(&func)));
                    }
                    self.consume_optional_separator();
                }
                (RuleActionSpec::Seq(steps), 0)
            }
            "function" => {
                self.skip_function_body();
                (
                    RuleActionSpec::Detect(inline_detect_variant(section, key, false).to_owned()),
                    0,
                )
            }
            other => panic!("unexpected rule value `{other}` for key `{key}`"),
        }
    }

    fn parse_optional_string(&mut self) -> Option<String> {
        self.skip_ws_and_comments();
        if matches!(self.peek_char(), Some('\'') | Some('"'))
            || self.check_long_bracket_open().is_some()
        {
            Some(self.parse_string_expr())
        } else {
            let ident = self.parse_ident();
            assert_eq!(ident, "nil", "expected string or nil, got `{ident}`");
            None
        }
    }
}
